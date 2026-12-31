use super::*;
use std::time::{Duration, Instant};
use tao::{
    event::Event,
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::{run_return::EventLoopExtRunReturn, windows::EventLoopBuilderExtWindows},
};
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{COMPLEXREGION, GetWindowRgnBox},
    UI::WindowsAndMessaging::IsWindowVisible,
};

// Browser screenshots omit any backing painted by the parent HWND. Exercise
// the embedded WebView2 and inspect the window Windows actually composites.
#[test]
#[ignore = "briefly shows a preview on the Windows desktop"]
fn native_preview_shape() -> Result<()> {
    let mut events = EventLoopBuilder::<Message>::with_user_event()
        .with_any_thread(true)
        .build();
    let path = std::env::temp_dir().join("SwarPreviewTest");
    let ui = Shell::new(&events, &path, true)?;
    let hwnd = ui.hud.hwnd() as HWND;
    let deadline = Instant::now() + Duration::from_secs(12);
    let mut sample_at = None;
    let mut samples = Vec::new();
    events.run_return(|event, _, flow| {
        if let Event::UserEvent(Message::Ui(v)) = event {
            if v["action"] == "ready" && v["hud"] == true {
                ui.emit(json!({"type":"start","escape":true,"reduced":true}));
                ui.emit(json!({"type":"preview","language":"hi","text":"Swar preview"}));
            }
            if v["action"] == "hudBounds" && v["full"] == samples.is_empty() && sample_at.is_none()
            {
                ui.show_hud(serde_json::from_value(v["bounds"].clone()).unwrap())
                    .unwrap();
                sample_at = Some(Instant::now() + Duration::from_millis(650));
            }
        }
        if sample_at.is_some_and(|t| Instant::now() >= t) {
            sample_at = None;
            let mut rect = RECT::default();
            let kind = unsafe { GetWindowRgnBox(hwnd, &mut rect) };
            let visible = unsafe { IsWindowVisible(hwnd) } != 0;
            let scale = ui.hud.scale_factor();
            let frame = ui.hud.outer_position().unwrap();
            let client = ui.hud.inner_position().unwrap();
            let (x, y) = (frame.x - client.x, frame.y - client.y);
            let bounds = [rect.left + x, rect.top + y, rect.right + x, rect.bottom + y]
                .map(|n| (n as f64 / scale).round() as i32);
            samples.push((visible, kind, bounds));
            if samples.len() == 1 {
                ui.emit(json!({"type":"cancel","text":"No speech detected"}));
            } else {
                ui.hide_hud();
            }
        }
        *flow = if samples.len() == 2 || Instant::now() >= deadline {
            ControlFlow::Exit
        } else {
            ControlFlow::WaitUntil(sample_at.unwrap_or(deadline))
        };
    });
    assert_eq!(samples.len(), 2, "No response from preview");
    for ((visible, kind, bounds), expected) in samples
        .into_iter()
        .zip([[16, 24, 500, 126], [138, 76, 378, 126]])
    {
        assert!(visible);
        assert_eq!(kind, COMPLEXREGION);
        assert!(
            bounds
                .into_iter()
                .zip(expected)
                .all(|(n, e)| (n - e).abs() <= 1),
            "{bounds:?}"
        );
    }
    Ok(())
}
