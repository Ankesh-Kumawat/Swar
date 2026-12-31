#![windows_subsystem = "windows"]
mod audio;
mod desktop;
mod engine;
mod settings;
mod shell;

use anyhow::{Context, Result, anyhow, ensure};
use desktop::{CANCEL, CYCLE, TALK, TalkKey, Target};
use engine::{Audio, Engine};
use serde_json::{Value, json};
use settings::{Entry, LANGS, Settings, save};
use shell::Shell;
use std::{
    fs,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    ptr,
    sync::{
        Arc, OnceLock,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::windows::EventLoopBuilderExtWindows,
};
use windows_sys::Win32::{
    Foundation::*, System::Threading::CreateMutexW, UI::WindowsAndMessaging::*,
};

type Proxy = EventLoopProxy<Message>;
enum Message {
    Ui(Value),
    Menu(String),
    Hotkey(i32),
    Level(u64, f32),
    Preview(u64, String, String),
    Final(u64, Result<(String, String)>),
    Delivered(u64, String),
    ModelProgress {
        file: String,
        downloaded: u64,
        total: u64,
        done: bool,
        error: Option<String>,
    },
}
struct Job {
    id: u64,
    cfg: Settings,
    audio: Receiver<Audio>,
}

fn recognition_worker(proxy: Proxy, initial: Option<Settings>) -> Sender<Job> {
    let (tx, rx) = mpsc::channel::<Job>();
    thread::spawn(move || {
        let mut engine = initial.and_then(|cfg| {
            std::panic::catch_unwind(|| {
                let mut engine = Engine::new().ok()?;
                engine.warm(&cfg);
                Some(engine)
            })
            .ok()
            .flatten()
        });
        for Job { id, cfg, audio } in rx {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if engine.is_none() {
                    engine = Some(Engine::new()?);
                }
                engine
                    .as_mut()
                    .unwrap()
                    .recognize(&cfg, audio, |lang, text| {
                        let _ = proxy.send_event(Message::Preview(
                            id,
                            lang.to_owned(),
                            text.to_owned(),
                        ));
                    })
            }))
            .unwrap_or_else(|_| {
                engine = None;
                Err(anyhow!(
                    "Recognition failed. Try again or choose another language."
                ))
            });
            let _ = proxy.send_event(Message::Final(id, result));
        }
    });
    tx
}

struct Recording {
    start: Instant,
    stop: Option<Sender<()>>,
    target: Option<Target>,
    hold: bool,
    release_deadline: Option<Instant>,
    duration: Option<u64>,
}

impl Recording {
    // Speech and microphone buffers can trail a key release by a few frames.
    // Keep streaming to the same decoder, without delaying an explicit Stop.
    const RELEASE_TAIL: Duration = Duration::from_millis(500);
    const LIMIT: Duration = Duration::from_secs(15 * 60);

    fn deadline(&mut self, now: Instant, released: bool) -> Instant {
        if self.hold && released {
            self.release_deadline
                .get_or_insert(now + Self::RELEASE_TAIL);
        }
        let limit = self.start + Self::LIMIT;
        self.release_deadline.map_or(limit, |at| at.min(limit))
    }
}

// A live preview has no expiry, including while recognition or typing is busy.
// Start the dismissal timer only when there is a final result or a notice.
#[derive(Clone, Copy)]
enum Hud {
    Hidden,
    Active,
    Result(Instant),
    Notice(Instant),
}

impl Hud {
    fn expires() -> Instant {
        Instant::now() + Duration::from_millis(2100)
    }

    fn deadline(self) -> Option<Instant> {
        match self {
            Self::Result(t) | Self::Notice(t) => Some(t),
            Self::Hidden | Self::Active => None,
        }
    }

    fn accepts(self, full: bool) -> bool {
        match self {
            Self::Hidden => false,
            Self::Active | Self::Result(_) => full,
            Self::Notice(_) => !full,
        }
    }
}

struct App {
    ui: Shell,
    proxy: Proxy,
    worker: Sender<Job>,
    path: PathBuf,
    settings: Settings,
    history: Vec<Entry>,
    recording: Option<Recording>,
    talk_key: TalkKey,
    serial: u64,
    inserting: bool,
    hud: Hud,
    editing_key: Option<Instant>,
    key_error: String,
    smoke: bool,
    ready: [bool; 2],
}

impl App {
    fn init(&self) {
        self.ui.main_only(
            json!({"type":"init","settings":self.settings,"languages":*LANGS,
            "history":self.history,"devices":audio::devices(),"keyError":self.key_error,
            "models":engine::model_catalog(),
            "modelsDir":engine::writable_models_dir().display().to_string()}),
        );
    }
    fn notify(&self, msg: &str) {
        self.ui.main_only(json!({"type":"toast","text":msg}));
    }
    fn end_preview(&mut self, success: bool) {
        if matches!(self.hud, Hud::Active) {
            self.hud = if success {
                Hud::Result(Hud::expires())
            } else {
                Hud::Notice(Hud::expires())
            };
        }
    }
    fn start(&mut self, hotkey: bool) -> Result<()> {
        ensure!(!self.inserting, "Finishing the previous dictation.");
        if let Some(r) = &mut self.recording {
            // Re-gripping the shortcut during the tail continues this take.
            if hotkey && r.hold && r.release_deadline.take().is_some() {
                return Ok(());
            }
            self.stop();
            return Ok(());
        }
        let target = Target::current();
        let external = hotkey && target.external(&self.ui.main);
        let show_hud = self.settings.overlay
            && (external
                || !self.ui.main.is_visible()
                || self.ui.main.is_minimized()
                || !self.ui.main.is_focused() && hotkey);
        self.serial += 1;
        let id = self.serial;
        let (stop, signal) = mpsc::channel();
        let (tx, audio) = mpsc::sync_channel(480);
        self.worker
            .send(Job {
                id,
                cfg: self.settings.clone(),
                audio,
            })
            .map_err(|_| anyhow!("Recognizer stopped. Restart Swar."))?;
        self.recording = Some(Recording {
            start: Instant::now(),
            stop: Some(stop),
            target: (external && self.settings.insert).then_some(target),
            hold: hotkey && self.settings.hold,
            release_deadline: None,
            duration: None,
        });
        let escape = desktop::escape(true);
        if let Some(tray) = &self.ui.tray {
            let _ = tray.set_tooltip(Some("Swar · Listening"));
        }
        let p = self.proxy.clone();
        let name = self.settings.mic.clone();
        thread::spawn(move || {
            let capture = audio::capture(&name, signal, &tx, |level| {
                let _ = p.send_event(Message::Level(id, level));
            });
            if let Err(e) = capture {
                let _ = tx.send(Audio::Error(e.to_string()));
            }
        });
        self.hud = if show_hud { Hud::Active } else { Hud::Hidden };
        self.ui.emit(json!({"type":"start","language":self.settings.language,"escape":escape,"reduced":self.settings.reduce_motion}));
        if !show_hud {
            self.ui.hide_hud()
        }
        Ok(())
    }
    fn stop(&mut self) {
        if let Some(r) = &mut self.recording
            && let Some(tx) = r.stop.take()
        {
            r.duration = Some(r.start.elapsed().as_millis() as u64);
            let _ = tx.send(());
            self.ui.emit(json!({"type":"processing"}));
        }
    }
    fn cancel(&mut self) {
        if self.recording.take().is_some() {
            self.serial += 1;
            desktop::escape(false);
            if let Some(tray) = &self.ui.tray {
                let _ = tray.set_tooltip(Some("Swar · Offline dictation"));
            }
            self.ui
                .emit(json!({"type":"cancel","text":"Dictation cancelled"}));
            self.end_preview(false);
        }
    }
    fn finish(&mut self, result: Result<(String, String)>) {
        let Some(r) = self.recording.take() else {
            return;
        };
        desktop::escape(false);
        if let Some(tray) = &self.ui.tray {
            let _ = tray.set_tooltip(Some("Swar · Offline dictation"));
        }
        let (language, text) = match result {
            Ok((lang, t)) if !t.is_empty() => (lang, t),
            other => {
                let msg = other
                    .err()
                    .map(|e| format!("{e:#}"))
                    .unwrap_or_else(|| "No speech detected".to_string());
                self.ui.emit(json!({"type":"cancel","text":msg}));
                self.end_preview(false);
                return;
            }
        };
        let entry = Entry {
            language,
            text,
            at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            duration: r
                .duration
                .unwrap_or_else(|| r.start.elapsed().as_millis() as u64),
        };
        self.ui
            .emit(json!({"type":"done","entry":entry,"typing":r.target.is_some()}));
        if let Some(target) = r.target {
            self.inserting = true;
            let p = self.proxy.clone();
            let id = self.serial;
            let text = entry.text.clone();
            thread::spawn(move || {
                let status = target
                    .insert(&text)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "Sent to app".into());
                let _ = p.send_event(Message::Delivered(id, status));
            });
        } else {
            self.end_preview(true);
        }
        self.history.insert(0, entry);
        self.history.truncate(100);
        if self.settings.history && save(&self.path.join("history.json"), &self.history).is_err() {
            self.notify("Could not save history.");
        }
        self.send_history();
    }
    fn send_history(&self) {
        self.ui
            .main_only(json!({"type":"history","items":self.history}));
    }
    fn refresh_keys(&mut self) {
        self.editing_key = None;
        self.key_error = desktop::configure(&self.settings)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
    }
    fn update(&mut self, next: Settings) -> Result<()> {
        ensure!(
            self.recording.is_none(),
            "Finish dictating before changing settings."
        );
        next.validate()?;
        let register = self.editing_key.is_some()
            || next.talk != self.settings.talk
            || next.cycle != self.settings.cycle;
        if register {
            desktop::configure(&next)?;
        }
        let history_path = self.path.join("history.json");
        if self.settings.history && !next.history && history_path.exists() {
            fs::remove_file(&history_path).context("Could not remove saved history.")?;
        }
        save(&self.path.join("settings.json"), &next).context("Could not save settings.")?;
        if next.history != self.settings.history {
            self.history.clear();
            self.send_history();
        }
        self.settings = next;
        self.editing_key = None;
        if register {
            self.key_error.clear()
        }
        self.send_settings();
        Ok(())
    }
    fn send_settings(&self) {
        self.ui.main_only(
            json!({"type":"settings","settings":self.settings,"keyError":self.key_error}),
        );
    }
    fn cycle(&mut self) -> Result<()> {
        ensure!(!self.inserting, "Finishing the previous dictation.");
        let mut cfg = self.settings.clone();
        cfg.language = cfg.next_language();
        let name =
            settings::language(&cfg.language).map_or("Auto · Favorites", |l| l.name.as_str());
        self.update(cfg)?;
        self.ui.emit(json!({"type":"cycle","text":name}));
        if self.settings.overlay {
            self.hud = Hud::Notice(Hud::expires());
        }
        Ok(())
    }
    fn command(&mut self, v: Value) -> Result<()> {
        let action = v["action"].as_str().unwrap_or_default();
        match action {
            "hudBounds" => {
                // Only reveal the window once the current HTML layout is known.
                // Ignore late replies after cancellation, hiding or a new hold.
                if v["full"]
                    .as_bool()
                    .is_some_and(|full| self.hud.accepts(full))
                {
                    self.ui
                        .show_hud(serde_json::from_value(v["bounds"].clone())?)?;
                }
            }
            "ready" => {
                let hud = v["hud"] == true;
                self.ready[hud as usize] = true;
                if !hud {
                    self.init();
                    if !self.smoke {
                        self.ui.open()
                    }
                }
            }
            "drag" => {
                let _ = self.ui.main.drag_window();
            }
            "maximize" => self.ui.main.set_maximized(!self.ui.main.is_maximized()),
            "minimize" => self.ui.main.set_minimized(true),
            "hide" => self.ui.hide(),
            "open" => self.ui.open(),
            "toggle" => self.start(false)?,
            "cancel" => self.cancel(),
            "cycle" => self.cycle()?,
            "rebind" if self.recording.is_none() => {
                desktop::clear_keys();
                self.editing_key = Some(Instant::now() + Duration::from_secs(20));
            }
            "resume" if self.editing_key.is_some() => {
                self.refresh_keys();
                self.send_settings();
            }
            "save" => self.update(serde_json::from_value(v["settings"].clone())?)?,
            "devices" => self
                .ui
                .main_only(json!({"type":"devices","devices":audio::devices()})),
            "copy" => {
                let text = v["text"].as_str().unwrap_or_default();
                if !text.is_empty() {
                    desktop::copy(&self.ui.main, text)?;
                    self.notify("Copied to clipboard");
                }
            }
            "clear" | "remove" => {
                let mut next = self.history.clone();
                if action == "clear" {
                    next.clear()
                } else {
                    next.retain(|e| v["at"] != e.at)
                }
                if self.settings.history {
                    save(&self.path.join("history.json"), &next)?;
                }
                self.history = next;
                self.send_history();
            }
            "models_list" => self.ui.main_only(json!({
                "type": "models",
                "models": engine::model_catalog(),
                "dir": engine::writable_models_dir().display().to_string()
            })),
            "download_model" => {
                let file = v["file"].as_str().unwrap_or_default().to_owned();
                if let Some(pack) = engine::MODEL_CATALOG.iter().find(|m| m.file == file) {
                    let proxy = self.proxy.clone();
                    let total = (pack.size_mb * 1_048_576.0) as u64;
                    let dir = engine::writable_models_dir();
                    thread::spawn(move || {
                        if let Err(e) = fs::create_dir_all(&dir) {
                            let _ = proxy.send_event(Message::ModelProgress {
                                file,
                                downloaded: 0,
                                total,
                                done: true,
                                error: Some(e.to_string()),
                            });
                            return;
                        }
                        let dest = dir.join(&file);
                        let part = dir.join(format!("{file}.part"));
                        let _ = fs::remove_file(&part);
                        let url = format!("https://raw.githubusercontent.com/dkaraush/tinyasr/main/models/{file}");
                        let child = Command::new("curl.exe")
                            .args(["-fsSL", "-o"])
                            .arg(&part)
                            .arg(&url)
                            .creation_flags(0x0800_0000)
                            .spawn();
                        let mut child = match child {
                            Ok(c) => c,
                            Err(e) => {
                                let _ = proxy.send_event(Message::ModelProgress {
                                    file,
                                    downloaded: 0,
                                    total,
                                    done: true,
                                    error: Some(format!("curl failed: {e}")),
                                });
                                return;
                            }
                        };
                        loop {
                            let downloaded = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
                            match child.try_wait() {
                                Ok(Some(status)) if status.success() => {
                                    if let Err(e) = fs::rename(&part, &dest) {
                                        let _ = proxy.send_event(Message::ModelProgress {
                                            file,
                                            downloaded,
                                            total,
                                            done: true,
                                            error: Some(e.to_string()),
                                        });
                                    } else {
                                        let final_len = fs::metadata(&dest).map(|m| m.len()).unwrap_or(total);
                                        let _ = proxy.send_event(Message::ModelProgress {
                                            file,
                                            downloaded: final_len,
                                            total: final_len.max(total),
                                            done: true,
                                            error: None,
                                        });
                                    }
                                    break;
                                }
                                Ok(Some(status)) => {
                                    let _ = fs::remove_file(&part);
                                    let _ = proxy.send_event(Message::ModelProgress {
                                        file,
                                        downloaded,
                                        total,
                                        done: true,
                                        error: Some(format!("Download failed ({status})")),
                                    });
                                    break;
                                }
                                Ok(None) => {
                                    let _ = proxy.send_event(Message::ModelProgress {
                                        file: file.clone(),
                                        downloaded,
                                        total,
                                        done: false,
                                        error: None,
                                    });
                                    thread::sleep(Duration::from_millis(180));
                                }
                                Err(e) => {
                                    let _ = fs::remove_file(&part);
                                    let _ = proxy.send_event(Message::ModelProgress {
                                        file,
                                        downloaded,
                                        total,
                                        done: true,
                                        error: Some(e.to_string()),
                                    });
                                    break;
                                }
                            }
                        }
                    });
                }
            }
            "delete_model" => {
                let file = v["file"].as_str().unwrap_or_default();
                if engine::MODEL_CATALOG.iter().any(|m| m.file == file) {
                    let _ = fs::remove_file(engine::writable_models_dir().join(file));
                    self.ui.main_only(json!({
                        "type": "models",
                        "models": engine::model_catalog(),
                        "dir": engine::writable_models_dir().display().to_string()
                    }));
                }
            }
            "quit" => {
                self.ui.tray.take();
                quit()
            }
            _ => {}
        }
        Ok(())
    }
    fn dispatch(&mut self, msg: Message) -> Result<()> {
        match msg {
            Message::Ui(v) => self.command(v)?,
            Message::Menu(action) => self.command(json!({"action":action}))?,
            Message::Hotkey(CANCEL) => self.cancel(),
            Message::Hotkey(TALK) if self.editing_key.is_none() => {
                if let Some(key) = &self.settings.talk
                    && self.talk_key.press(key)
                {
                    self.start(true)?;
                }
            }
            Message::Hotkey(CYCLE) if self.editing_key.is_none() => self.cycle()?,
            Message::Level(id, level)
                if id == self.serial
                    && self.recording.as_ref().is_some_and(|r| r.stop.is_some()) =>
            {
                self.ui.emit(json!({"type":"level","value":level}))
            }
            Message::Preview(id, lang, text) if id == self.serial => self
                .ui
                .emit(json!({"type":"preview","language":lang,"text":text})),
            Message::Final(id, result) if id == self.serial => self.finish(result),
            Message::Delivered(id, status) if id == self.serial => {
                self.inserting = false;
                self.ui.emit(json!({"type":"delivery","text":status}));
                self.end_preview(true);
            }
            Message::ModelProgress {
                file,
                downloaded,
                total,
                done,
                error,
            } => {
                self.ui.main_only(json!({
                    "type": "model_progress",
                    "file": file,
                    "downloaded": downloaded,
                    "total": total,
                    "done": done,
                    "error": error,
                }));
                if done {
                    self.ui.main_only(json!({
                        "type": "models",
                        "models": engine::model_catalog(),
                        "dir": engine::writable_models_dir().display().to_string()
                    }));
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn tick(&mut self) -> ControlFlow {
        let now = Instant::now();
        if self.editing_key.is_some_and(|t| now >= t) {
            self.refresh_keys();
            self.send_settings()
        }
        if self.hud.deadline().is_some_and(|t| now >= t) {
            self.hud = Hud::Hidden;
            self.ui.hide_hud()
        }
        let mut wake = self
            .hud
            .deadline()
            .into_iter()
            .chain(self.editing_key)
            .min();
        let released = self.talk_key.released(now);
        if self.talk_key.pending() {
            let poll = now + TalkKey::POLL;
            wake = Some(wake.map_or(poll, |t| t.min(poll)));
        }
        if let Some(r) = &mut self.recording
            && r.stop.is_some()
        {
            let deadline = r.deadline(now, released);
            if now >= deadline {
                self.stop();
            } else {
                wake = Some(wake.map_or(deadline, |t| t.min(deadline)));
            }
        }
        wake.map_or(ControlFlow::Wait, ControlFlow::WaitUntil)
    }
}

fn quit() -> ! {
    desktop::clear_keys();
    desktop::escape(false);
    std::process::exit(0)
}

fn run(smoke: bool) -> Result<()> {
    if !smoke {
        unsafe {
            let handle = CreateMutexW(ptr::null(), 0, windows_sys::w!("Local\\SwarDictation0"));
            ensure!(!handle.is_null(), "Could not start Swar.");
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let hwnd = FindWindowW(ptr::null(), windows_sys::w!("Swar — Dictation"));
                if !hwnd.is_null() {
                    ShowWindow(hwnd, SW_RESTORE);
                    SetForegroundWindow(hwnd);
                }
                return Ok(());
            }
        }
    }
    let path = if smoke {
        std::env::temp_dir().join("SwarSmoke")
    } else {
        let local =
            PathBuf::from(std::env::var_os("LOCALAPPDATA").context("Missing LOCALAPPDATA")?);
        // Keep existing preferences and local history in place across the rename.
        ["Swar", "SwarLipi", "Vela"]
            .into_iter()
            .map(|name| local.join(name))
            .find(|dir| dir.join("settings.json").is_file())
            .unwrap_or_else(|| local.join("Swar"))
    };
    fs::create_dir_all(&path)?;
    let settings: Settings = fs::read(path.join("settings.json"))
        .ok()
        .and_then(|s| serde_json::from_slice::<Settings>(&s).ok())
        .filter(|s| s.validate().is_ok())
        .unwrap_or_default();
    let history = if settings.history {
        fs::read(path.join("history.json"))
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or_default()
    } else {
        vec![]
    };
    let proxy_slot = Arc::new(OnceLock::<Proxy>::new());
    let p = proxy_slot.clone();
    let mut builder = EventLoopBuilder::<Message>::with_user_event();
    builder.with_msg_hook(move |msg| {
        let msg = unsafe { &*msg.cast::<MSG>() };
        if msg.message == WM_HOTKEY && matches!(msg.wParam as i32, TALK | CYCLE | CANCEL) {
            if let Some(p) = p.get() {
                let _ = p.send_event(Message::Hotkey(msg.wParam as i32));
            }
            return true;
        }
        false
    });
    let events = builder.build();
    let proxy = events.create_proxy();
    let _ = proxy_slot.set(proxy.clone());
    let ui = Shell::new(&events, &path, smoke)?;
    let worker = recognition_worker(proxy.clone(), (!smoke).then(|| settings.clone()));
    let mut app = App {
        ui,
        proxy,
        worker,
        path,
        settings,
        history,
        serial: 0,
        recording: None,
        talk_key: TalkKey::default(),
        inserting: false,
        hud: Hud::Hidden,
        editing_key: None,
        key_error: String::new(),
        smoke,
        ready: [false; 2],
    };
    if !smoke {
        app.refresh_keys()
    }
    let mut smoke_sent = false;
    let mut smoke_ack = [false; 2];
    let deadline = Instant::now() + Duration::from_secs(15);
    events.run(move |event, _, flow| {
        match event {
            Event::UserEvent(Message::Ui(v)) if smoke && v["action"] == "checked" => {
                smoke_ack[(v["hud"] == true) as usize] = true;
            }
            Event::UserEvent(Message::Hotkey(CYCLE)) if smoke => {
                app.ui.emit(json!({"type":"check"}));
            }
            Event::UserEvent(msg) => {
                if let Err(e) = app.dispatch(msg) {
                    app.refresh_keys();
                    app.send_settings();
                    app.notify(&format!("{e:#}"));
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => app.ui.hide(),
            Event::WindowEvent {
                event: WindowEvent::Focused(true),
                window_id,
                ..
            } if window_id == app.ui.main.id() => {
                app.ui.main_only(json!({"type":"hidden","value":false}))
            }
            Event::WindowEvent {
                event: WindowEvent::Focused(false),
                window_id,
                ..
            } if window_id == app.ui.main.id() && app.editing_key.is_some() => {
                app.refresh_keys();
                app.send_settings();
            }
            _ => {}
        }
        *flow = app.tick();
        if smoke {
            if app.ready == [true, true] && !smoke_sent {
                // Only exercise this process' message loop. Do not synthesize real keystrokes.
                smoke_sent = true;
                unsafe {
                    PostThreadMessageW(
                        windows_sys::Win32::System::Threading::GetCurrentThreadId(),
                        WM_HOTKEY,
                        CYCLE as usize,
                        0,
                    );
                }
            }
            if smoke_ack == [true, true] {
                *flow = ControlFlow::Exit
            } else if Instant::now() >= deadline {
                std::process::exit(3)
            } else {
                *flow = ControlFlow::WaitUntil(deadline)
            }
        }
    });
}

fn main() {
    let smoke = std::env::args().any(|a| a == "--smoke-test");
    if let Err(e) = run(smoke) {
        if !smoke {
            desktop::warning(&format!("{e:#}"))
        } else {
            eprintln!("{e:#}")
        }
        std::process::exit(1)
    }
}
