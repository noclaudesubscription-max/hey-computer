// Copyright © 2026 Mayank Singh. All rights reserved.
//! Cursor companion: a transparent, click-through, non-activating window that follows the cursor.
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};

static VISIBLE: AtomicBool = AtomicBool::new(false);
/// While a result is on screen the bubble stays put (and takes clicks) so it can be clicked away.
static FROZEN: AtomicBool = AtomicBool::new(false);
const W: f64 = 400.0;
const H: f64 = 280.0;

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let win = WebviewWindowBuilder::new(app, "overlay", WebviewUrl::App("index.html#/overlay".into()))
        .title("Hey Computer overlay")
        .inner_size(W, H)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build()?;
    let _ = win.set_ignore_cursor_events(true);
    if let Ok(h) = win.hwnd() {
        unsafe {
            let hwnd = HWND(h.0 as *mut _);
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let add = (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TRANSPARENT.0) as isize;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | add);
        }
    }
    Ok(())
}

pub fn set_visible(app: &AppHandle, on: bool) {
    if VISIBLE.swap(on, Ordering::SeqCst) == on { return; }
    if let Some(w) = app.get_webview_window("overlay") {
        if on { follow_once(app); let _ = w.show(); } else { let _ = w.hide(); }
    }
}

fn follow_once(app: &AppHandle) {
    if FROZEN.load(Ordering::SeqCst) { return; }
    let Some(w) = app.get_webview_window("overlay") else { return };
    let (cx, cy) = crate::insert::cursor_pos();
    let size = w.outer_size().map(|s| (s.width as i32, s.height as i32)).unwrap_or((W as i32, H as i32));
    let (mut x, mut y) = (cx + 24, cy + 28);
    // Keep fully on the monitor that holds the cursor (multi-monitor + DPI aware: all physical pixels).
    if let Ok(Some(m)) = app.monitor_from_point(cx as f64, cy as f64) {
        let (mp, ms) = (m.position(), m.size());
        let (right, bottom) = (mp.x + ms.width as i32, mp.y + ms.height as i32);
        if x + size.0 > right { x = cx - 24 - size.0; }
        if y + size.1 > bottom { y = cy - 28 - size.1; }
        x = x.max(mp.x);
        y = y.max(mp.y);
    }
    let _ = w.set_position(PhysicalPosition::new(x, y));
}

/// Interactive = the bubble holds still and accepts a click (used for finished results).
pub fn set_interactive(app: &AppHandle, on: bool) {
    if FROZEN.swap(on, Ordering::SeqCst) == on { return; }
    if let Some(w) = app.get_webview_window("overlay") { let _ = w.set_ignore_cursor_events(!on); }
}

/// Fit the window to the bubble so the invisible area around it never blocks clicks.
pub fn resize(app: &AppHandle, w: f64, h: f64) {
    if let Some(win) = app.get_webview_window("overlay") {
        let _ = win.set_size(tauri::LogicalSize::new(w.clamp(40.0, 600.0), h.clamp(30.0, 500.0)));
    }
}

pub fn spawn_follow(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || loop {
        if VISIBLE.load(Ordering::SeqCst) { follow_once(&app); }
        std::thread::sleep(Duration::from_millis(16));
    });
}
