use crate::settings::{LANGS, Settings, language};
use anyhow::{Context, Result, anyhow, bail};
use flate2::read::GzDecoder;
use serde_json::{Value, json};
use std::{collections::VecDeque, fs, io::Read, path::PathBuf, sync::mpsc::Receiver};
use tinyasr::{Event, Files, Models, Session, Word, lid};

pub enum Audio {
    Samples(Vec<f32>),
    Stop,
    Error(String),
}

pub struct Engine {
    root: PathBuf,
    vad: Vec<u8>,
    paragraphs: Vec<u8>,
    detector: lid::Model,
    // Keep the two most recently used packs in memory, regardless of catalog size.
    cache: VecDeque<(String, Models)>,
}

pub struct ModelPack {
    pub file: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub size_mb: f32,
}

pub const MODEL_CATALOG: &[ModelPack] = &[
    ModelPack { file: "silero_vad.onnx.gz", name: "Voice Activity (Silero VAD)", category: "Core", size_mb: 1.85 },
    ModelPack { file: "tinylid.bin.gz", name: "Language ID (TinyLID)", category: "Core", size_mb: 3.70 },
    ModelPack { file: "tinypar.tpar.gz", name: "Punctuation (TinyPar)", category: "Core", size_mb: 0.68 },
    ModelPack { file: "hi-mr-ur.tzf.gz", name: "Hindi · Marathi · Urdu", category: "Pack", size_mb: 30.37 },
    ModelPack { file: "en-es-it-pt.tzf.gz", name: "English · Spanish · Italian · Portuguese", category: "Pack", size_mb: 30.71 },
    ModelPack { file: "gu-bn-pa-si-or-as.tzf.gz", name: "Gujarati · Bengali · Punjabi · Odia · Assamese", category: "Pack", size_mb: 36.52 },
    ModelPack { file: "ta-te-kn-ml.tzf.gz", name: "Tamil · Telugu · Kannada · Malayalam", category: "Pack", size_mb: 36.95 },
    ModelPack { file: "bn.tzf.gz", name: "Bengali", category: "Pack", size_mb: 34.17 },
    ModelPack { file: "fr-de.tzf.gz", name: "French · German", category: "Pack", size_mb: 30.78 },
    ModelPack { file: "en-ru-uk.tzf.gz", name: "English · Russian · Ukrainian", category: "Pack", size_mb: 31.85 },
    ModelPack { file: "zh.tzf.gz", name: "Chinese (Mandarin)", category: "Pack", size_mb: 35.52 },
    ModelPack { file: "yue.tzf.gz", name: "Cantonese", category: "Pack", size_mb: 37.89 },
    ModelPack { file: "ja.tzf.gz", name: "Japanese", category: "Pack", size_mb: 36.97 },
    ModelPack { file: "ko.tzf.gz", name: "Korean", category: "Pack", size_mb: 36.02 },
    ModelPack { file: "ar.tzf.gz", name: "Arabic", category: "Pack", size_mb: 29.84 },
    ModelPack { file: "fa.tzf.gz", name: "Persian", category: "Pack", size_mb: 34.16 },
    ModelPack { file: "en-fa.tzf.gz", name: "English · Persian", category: "Pack", size_mb: 28.72 },
    ModelPack { file: "en-km.tzf.gz", name: "English · Khmer", category: "Pack", size_mb: 28.73 },
    ModelPack { file: "tr-az.tzf.gz", name: "Turkish · Azerbaijani", category: "Pack", size_mb: 29.86 },
    ModelPack { file: "id-ms.tzf.gz", name: "Indonesian · Malay", category: "Pack", size_mb: 29.86 },
    ModelPack { file: "vi.tzf.gz", name: "Vietnamese", category: "Pack", size_mb: 35.09 },
    ModelPack { file: "th-lo.tzf.gz", name: "Thai · Lao", category: "Pack", size_mb: 35.10 },
    ModelPack { file: "my.tzf.gz", name: "Burmese", category: "Pack", size_mb: 34.18 },
    ModelPack { file: "nl-sv-no-da-is-af.tzf.gz", name: "Dutch · Swedish · Norwegian · Danish", category: "Pack", size_mb: 36.50 },
    ModelPack { file: "pl-cs-sk.tzf.gz", name: "Polish · Czech · Slovak", category: "Pack", size_mb: 30.34 },
    ModelPack { file: "bg-sr-hr-bs-sl-mk.tzf.gz", name: "South Slavic (BG · SR · HR · SL · MK)", category: "Pack", size_mb: 35.09 },
    ModelPack { file: "ro-sq.tzf.gz", name: "Romanian · Albanian", category: "Pack", size_mb: 35.10 },
    ModelPack { file: "hu-fi-et.tzf.gz", name: "Hungarian · Finnish · Estonian", category: "Pack", size_mb: 36.02 },
    ModelPack { file: "el.tzf.gz", name: "Greek", category: "Pack", size_mb: 34.18 },
    ModelPack { file: "he.tzf.gz", name: "Hebrew", category: "Pack", size_mb: 36.05 },
    ModelPack { file: "be.tzf.gz", name: "Belarusian", category: "Pack", size_mb: 35.07 },
    ModelPack { file: "lt-lv.tzf.gz", name: "Lithuanian · Latvian", category: "Pack", size_mb: 35.10 },
    ModelPack { file: "ka-hy.tzf.gz", name: "Georgian · Armenian", category: "Pack", size_mb: 35.11 },
    ModelPack { file: "kk-ky.tzf.gz", name: "Kazakh · Kyrgyz", category: "Pack", size_mb: 36.02 },
    ModelPack { file: "uz.tzf.gz", name: "Uzbek", category: "Pack", size_mb: 32.61 },
    ModelPack { file: "tg.tzf.gz", name: "Tajik", category: "Pack", size_mb: 35.04 },
    ModelPack { file: "tk.tzf.gz", name: "Turkmen", category: "Pack", size_mb: 35.07 },
    ModelPack { file: "tt-ba.tzf.gz", name: "Tatar · Bashkir", category: "Pack", size_mb: 36.01 },
    ModelPack { file: "ku.tzf.gz", name: "Kurdish", category: "Pack", size_mb: 35.08 },
    ModelPack { file: "mn.tzf.gz", name: "Mongolian", category: "Pack", size_mb: 35.01 },
    ModelPack { file: "am.tzf.gz", name: "Amharic", category: "Pack", size_mb: 35.03 },
];

fn appdata_models_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Swar").join("models"))
}

pub fn writable_models_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors().skip(1).take(4) {
            for path in [dir.join("tinyasr/models"), dir.join("models")] {
                if path.is_dir() && fs::OpenOptions::new().create(true).write(true).open(path.join(".write_test")).is_ok() {
                    let _ = fs::remove_file(path.join(".write_test"));
                    return path;
                }
            }
        }
    }
    appdata_models_dir().unwrap_or_else(|| PathBuf::from("models"))
}

pub fn model_catalog() -> Vec<Value> {
    let dir = writable_models_dir();
    let alt = root_dir().ok();
    MODEL_CATALOG
        .iter()
        .map(|m| {
            let installed = dir.join(m.file).is_file()
                || alt.as_ref().is_some_and(|a| a.join(m.file).is_file());
            json!({
                "file": m.file,
                "name": m.name,
                "category": m.category,
                "sizeMb": m.size_mb,
                "installed": installed,
            })
        })
        .collect()
}

fn root_dir() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    for dir in exe.ancestors().skip(1).take(4) {
        for path in [dir.join("models"), dir.join("tinyasr/models")] {
            if path.join("tinylid.bin.gz").is_file() {
                return Ok(path);
            }
        }
    }
    if let Some(dir) = appdata_models_dir()
        && dir.join("tinylid.bin.gz").is_file()
    {
        return Ok(dir);
    }
    bail!("Model folder missing. Download Core models in the Models tab.")
}

fn read_model(root: &std::path::Path, file: &str) -> Result<Vec<u8>> {
    let path = root.join(format!("{file}.gz"));
    let mut bytes = Vec::new();
    GzDecoder::new(fs::File::open(&path).with_context(|| format!("Missing {file}.gz"))?)
        .read_to_end(&mut bytes)
        .with_context(|| format!("Could not unpack {file}"))?;
    Ok(bytes)
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4))
}

impl Engine {
    pub fn new() -> Result<Self> {
        let root = root_dir()?;
        let vad = read_model(&root, "silero_vad.onnx")?;
        let paragraphs = read_model(&root, "tinypar.tpar")?;
        let mut detector =
            lid::Model::from_bytes(&read_model(&root, "tinylid.bin")?).map_err(|e| anyhow!(e))?;
        detector.set_vad(&vad).map_err(|e| anyhow!(e))?;
        detector.set_threads(threads());
        Ok(Self {
            root,
            vad,
            paragraphs,
            detector,
            cache: VecDeque::new(),
        })
    }

    pub fn warm(&mut self, settings: &Settings) {
        // This is only a hint. A missing pack shouldn't block the rest of the catalog.
        if language(&settings.language).is_some() {
            let _ = self.load(&settings.language);
        } else {
            for code in settings.favorites.iter().take(2) {
                let _ = self.load(code);
            }
        }
    }

    fn load(&mut self, code: &str) -> Result<()> {
        let pack = &language(code).context("Unrecognized language")?.model;
        let entry = if let Some(i) = self.cache.iter().position(|(file, _)| file == pack) {
            self.cache.remove(i).unwrap()
        } else {
            self.cache.truncate(1);
            let asr = read_model(&self.root, &format!("{pack}.tzf"))?;
            let mut models = Models::load(Files {
                asr: &asr,
                vad: &self.vad,
            })
            .map_err(|e| anyhow!(e))?;
            models
                .set_para(Some(&self.paragraphs))
                .map_err(|e| anyhow!(e))?;
            models.set_threads(threads());
            (pack.clone(), models)
        };
        self.cache.push_front(entry);
        Ok(())
    }

    pub fn recognize(
        &mut self,
        settings: &Settings,
        source: Receiver<Audio>,
        mut preview: impl FnMut(&str, &str),
    ) -> Result<(String, String)> {
        let candidates: Vec<_> = match settings.language.as_str() {
            "auto" => settings.favorites.iter().map(String::as_str).collect(),
            "all" => LANGS.iter().map(|l| l.code.as_str()).collect(),
            _ => vec![],
        };
        let mut lang = settings.language.clone();
        let mut prefix = Vec::new();
        let mut stopped = false;
        let mut confirm = false;
        if !candidates.is_empty() {
            // Buffer first speech, not just the first second of a possibly silent microphone.
            // Reuse that same audio for the recognizer, so the first word isn't lost.
            let wide_search = candidates.len() > 5;
            let mut next_check = if wide_search { 36_864 } else { 20_480 };
            loop {
                match receive(&source)? {
                    Some(frame) => prefix.extend(frame),
                    None => stopped = true,
                }
                if !stopped && prefix.len() < next_check {
                    continue;
                }
                next_check = prefix.len() + 8_192;
                if !stopped {
                    let samples = self.detector.speech(&prefix).map_or(0, |x| x.len());
                    if samples == 0 && prefix.len() > 80_000 {
                        // Bound silent pre-roll, but preserve a short word followed by a long pause.
                        prefix.drain(..48_000);
                        next_check -= 48_000;
                        continue;
                    }
                    let required = if wide_search { 32_000 } else { 17_600 };
                    if samples < required && prefix.len() <= 80_000 {
                        continue;
                    }
                }
                if let Some((choice, confidence)) = self.detector.detect(&prefix, &candidates) {
                    lang = choice;
                    confirm = !stopped && confidence < 0.97;
                    break;
                }
                if stopped {
                    return Ok((lang, String::new()));
                }
            }
        }
        'select: loop {
            preview(&lang, "");
            self.load(&lang)?;
            let options = tinyasr::Options {
                low_cpu: settings.low_cpu,
                ..Default::default()
            };
            let mut session =
                Session::new(&self.cache[0].1, &lang, options).map_err(|e| anyhow!(e))?;
            let phrases: Vec<_> = settings.words.iter().map(String::as_str).collect();
            session.set_context_phrases(&phrases, 0.0);
            let mut text = Transcript::default();
            for chunk in prefix.chunks(1600) {
                text.update(session.push(chunk));
            }
            if !prefix.is_empty() && !stopped {
                preview(&lang, &text.current());
            }
            let first_len = prefix.len();
            if !confirm {
                prefix.clear()
            }
            while !stopped {
                let frame = receive(&source)?;
                stopped = frame.is_none();
                if confirm {
                    if let Some(chunk) = &frame {
                        prefix.extend_from_slice(chunk);
                    }
                    // Give short or ambiguous openings one more chance, then lock the language.
                    if stopped || prefix.len() >= 72_000 {
                        confirm = false;
                        if prefix.len() >= first_len + 8_000
                            && let Some((new, p)) = self.detector.detect(&prefix, &candidates)
                            && new != lang
                            && p > 0.45
                        {
                            lang = new;
                            continue 'select;
                        }
                        prefix.clear();
                    }
                }
                if let Some(data) = frame
                    && text.update(session.push(&data))
                {
                    preview(&lang, &text.current());
                }
            }
            text.update(session.finish());
            let result = settings.format(&text.committed, &lang);
            return Ok((lang, result));
        }
    }
}

fn receive(rx: &Receiver<Audio>) -> Result<Option<Vec<f32>>> {
    match rx.recv().context("Microphone stream disconnected")? {
        Audio::Stop => Ok(None),
        Audio::Samples(data) => Ok(Some(data)),
        Audio::Error(msg) => bail!("{msg}"),
    }
}

#[derive(Default)]
struct Transcript {
    committed: String,
    pending: Vec<Word>,
}

fn append(s: &mut String, words: &[Word]) {
    for w in words {
        if !s.is_empty() && !w.join && !w.text.starts_with('\n') && !s.ends_with('\n') {
            s.push(' ');
        }
        s.push_str(&w.text);
    }
}

impl Transcript {
    fn update(&mut self, events: Vec<Event>) -> bool {
        let mut changed = false;
        for e in events {
            match e {
                Event::Commit(words) => {
                    append(&mut self.committed, &words);
                    self.pending.clear();
                }
                Event::Replace(words) => {
                    self.committed.clear();
                    append(&mut self.committed, &words);
                    self.pending.clear();
                }
                Event::Partial { mut open, tail } => {
                    open.extend(tail);
                    self.pending = open;
                }
                Event::Eou { .. } => continue,
            }
            changed = true;
        }
        changed
    }
    fn current(&self) -> String {
        let mut s = self.committed.clone();
        append(&mut s, &self.pending);
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    #[test]
    fn partial_commit_replace_and_spacing() {
        let word = |s: &str, join| Word {
            text: s.to_owned(),
            start: 0.,
            end: 1.,
            join,
        };
        let mut t = Transcript::default();
        t.update(vec![Event::Partial {
            open: vec![word("One", false)],
            tail: vec![word("too", false)],
        }]);
        assert_eq!(t.current(), "One too");
        t.update(vec![Event::Commit(vec![
            word("One", false),
            word("two", false),
        ])]);
        assert_eq!(t.current(), "One two");
        t.update(vec![Event::Replace(vec![
            word("你好", false),
            word("！", true),
            word("\n", false),
            word("Hi", false),
        ])]);
        assert_eq!(t.current(), "你好！\nHi");
    }

    #[test]
    #[ignore = "loads all local model packs"]
    fn verify_catalog() -> Result<()> {
        let mut engine = Engine::new()?;
        let mut packs = std::collections::BTreeSet::new();
        for l in LANGS.iter() {
            packs.insert(&l.model);
        }
        for pack in &packs {
            let mut entries = LANGS.iter().filter(|l| &l.model == *pack).peekable();
            engine.load(&entries.peek().unwrap().code)?;
            let models = &engine.cache[0].1;
            for l in entries {
                Session::new(models, &l.code, Default::default())
                    .map_err(|e| anyhow!("{}: {e}", l.name))?;
            }
        }
        println!("Checked {} modes from {} packs", LANGS.len(), packs.len());
        println!("Detector: {:?}", engine.detector.languages());
        Ok(())
    }

    #[test]
    #[ignore = "runs offline speech inference on a supplied 16 kHz s16le fixture"]
    fn speech_stream() -> Result<()> {
        stream_fixture("SWAR_TEST_PCM", "en")
    }
    #[test]
    #[ignore = "requires synthetic Hindi from tests/hindi_fixture.py"]
    fn hindi_stream() -> Result<()> {
        stream_fixture("SWAR_HINDI_PCM", "hi")
    }

    fn stream_fixture(path: &str, expected: &str) -> Result<()> {
        let mut engine = Engine::new()?;
        let bytes = fs::read(std::env::var(path)?)?;
        for mode in [expected, "auto", "all", "silence"] {
            let (tx, rx) = mpsc::channel();
            let mut cfg = Settings::default();
            if mode == "silence" {
                tx.send(Audio::Samples(vec![0.; 32_000])).unwrap();
            } else {
                cfg.language = mode.to_owned();
                for frame in bytes.chunks(1024) {
                    tx.send(Audio::Samples(
                        frame
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|s| i16::from_le_bytes(*s) as f32 / 32768.)
                            .collect(),
                    ))
                    .unwrap();
                }
            }
            tx.send(Audio::Stop).unwrap();
            let mut partials = 0;
            let start = std::time::Instant::now();
            let mut first = None;
            let (lang, text) = engine.recognize(&cfg, rx, |_, s| {
                if !s.is_empty() {
                    first.get_or_insert(start.elapsed().as_millis());
                    partials += 1;
                }
            })?;
            println!(
                "{mode} -> {lang}, {partials} live updates, first {first:?} ms, total {} ms, {text}",
                start.elapsed().as_millis()
            );
            if mode == "silence" {
                assert!(text.is_empty())
            } else {
                assert_eq!(lang, expected);
                assert!(partials > 0);
                if expected == "en" {
                    assert!(text.to_lowercase().contains("morning"))
                } else {
                    assert!(text.contains("नमस्ते") || text.contains("मौसम"))
                }
            }
        }
        Ok(())
    }
}
