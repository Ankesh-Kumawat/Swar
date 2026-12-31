use crate::{Message, Proxy, desktop};
use anyhow::Result;
use serde_json::{Value, json};
use std::{path::Path, sync::Arc};
use tao::{
    dpi::{LogicalSize, PhysicalPosition},
    event_loop::EventLoop,
    platform::windows::{WindowBuilderExtWindows, WindowExtWindows},
    window::{Window, WindowBuilder},
};
use tray_icon::{
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};
use windows_sys::Win32::{Foundation::HWND, Graphics::Dwm::*};
use wry::{WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows};

const ICON: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icon.rgba"));

fn tray(proxy: Proxy) -> Result<TrayIcon> {
    let menu = Menu::new();
    menu.append_items(&[
        &MenuItem::with_id("open", "Open Swar", true, None),
        &MenuItem::with_id("toggle", "Start / stop dictation", true, None),
        &MenuItem::with_id("cycle", "Next language", true, None),
        &MenuItem::with_id("quit", "Quit Swar", true, None),
    ])?;
    let p = proxy.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |e| {
        let _ = p.send_event(Message::Menu(e.id.0));
    })));
    TrayIconEvent::set_event_handler(Some(move |e| {
        if matches!(
            e,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
        ) {
            let _ = proxy.send_event(Message::Menu("open".into()));
        }
    }));
    Ok(TrayIconBuilder::new()
        .with_tooltip("Swar · Offline dictation")
        .with_icon(tray_icon::Icon::from_rgba(ICON.to_vec(), 64, 64)?)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()?)
}

fn webview(context: &mut WebContext, window: &Window, proxy: Proxy, hud: bool) -> Result<WebView> {
    let html = include_str!("../web/index.html")
        .replace(
            r#"<link rel="stylesheet" href="style.css">"#,
            &format!("<style>{}</style>", include_str!("../web/style.css")),
        )
        .replace(
            r#"<script src="art.js"></script>"#,
            &format!("<script>{}</script>", include_str!("../web/art.js")),
        )
        .replace(
            r#"<script src="app.js"></script>"#,
            &format!("<script>{}</script>", include_str!("../web/app.js")),
        )
        .replace(
            "data-view=\"main\"",
            if hud {
                "data-view=\"hud\""
            } else {
                "data-view=\"main\""
            },
        );
    let builder = WebViewBuilder::new_with_web_context(context);
    let builder = if hud {
        // The HUD uses an exact native clipping region. Keep the backing dark
        // so even the antialiased rim matches the glass while its shape changes.
        builder.with_background_color((21, 24, 39, 255))
    } else {
        builder.with_transparent(true)
    };
    let view = builder
        .with_focused(false)
        .with_incognito(true)
        .with_browser_accelerator_keys(false)
        .with_default_context_menus(false)
        .with_devtools(false)
        .with_hotkeys_zoom(false)
        .with_navigation_handler(|url| url == "about:blank" || url.starts_with("data:text/html"))
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            if let Ok(value) = serde_json::from_str::<Value>(req.body()) {
                let _ = proxy.send_event(Message::Ui(value));
            }
        })
        .with_html(html)
        .build(window)?;
    Ok(view)
}

pub struct Shell {
    main_view: WebView,
    hud_view: WebView,
    pub main: Window,
    hud: Window,
    pub tray: Option<TrayIcon>,
    _context: WebContext,
}

impl Shell {
    pub fn new(events: &EventLoop<Message>, path: &Path, smoke: bool) -> Result<Self> {
        let proxy = events.create_proxy();
        let main = WindowBuilder::new()
            .with_title("Swar — Dictation")
            .with_decorations(false)
            .with_transparent(true)
            .with_undecorated_shadow(true)
            .with_visible(false)
            .with_focused(false)
            .with_window_icon(Some(tao::window::Icon::from_rgba(ICON.to_vec(), 64, 64)?))
            .with_inner_size(LogicalSize::new(1000., 680.))
            .with_min_inner_size(LogicalSize::new(740., 510.))
            .build(events)?;
        if let Some(monitor) = events.primary_monitor() {
            let area = monitor.size();
            let scale = monitor.scale_factor();
            let width = 1000_f64.min(area.width as f64 / scale - 50.).max(740.);
            let height = 680_f64.min(area.height as f64 / scale - 90.).max(510.);
            main.set_inner_size(LogicalSize::new(width, height));
            main.set_outer_position(PhysicalPosition::new(
                (area.width as f64 - width * scale) / 2.,
                (area.height as f64 - height * scale) * 0.4,
            ));
        }
        let _ = window_vibrancy::apply_acrylic(&main, Some((17, 19, 31, 185)));
        unsafe {
            let style = DWMWCP_ROUND;
            DwmSetWindowAttribute(
                main.hwnd() as HWND,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&style as *const i32).cast(),
                4,
            );
        }
        let hud = WindowBuilder::new()
            .with_title("Swar live preview")
            .with_inner_size(LogicalSize::new(516., 138.))
            .with_resizable(false)
            .with_transparent(false)
            .with_visible(false)
            .with_focused(false)
            .with_focusable(false)
            .with_skip_taskbar(true)
            .with_decorations(false)
            .with_always_on_top(true)
            .build(events)?;
        hud.set_ignore_cursor_events(true)?;
        desktop::init_overlay(&hud);
        let mut context = WebContext::new(Some(path.join("WebView")));
        let main_view = webview(&mut context, &main, proxy.clone(), false)?;
        let hud_view = webview(&mut context, &hud, proxy.clone(), true)?;
        let tray = if smoke { None } else { Some(tray(proxy)?) };
        Ok(Self {
            main_view,
            hud_view,
            main,
            hud,
            tray,
            _context: context,
        })
    }

    pub fn open(&self) {
        self.main_only(json!({"type":"hidden","value":false}));
        self.main.set_visible(true);
        self.main.set_minimized(false);
        self.main.set_focus();
    }
    pub fn hide(&self) {
        self.main_only(json!({"type":"hidden","value":true}));
        self.main.set_visible(false);
    }
    pub fn show_hud(&self, bounds: [f64; 5]) -> Result<()> {
        desktop::show_overlay(&self.hud, bounds)
    }
    pub fn hide_hud(&self) {
        desktop::hide_overlay(&self.hud)
    }
    pub fn emit(&self, value: Value) {
        let call = format!("window.swar?.({value})");
        let _ = self.main_view.evaluate_script(&call);
        let _ = self.hud_view.evaluate_script(&call);
    }
    pub fn main_only(&self, value: Value) {
        let _ = self
            .main_view
            .evaluate_script(&format!("window.swar?.({value})"));
    }
}

#[cfg(test)]
mod tests;
