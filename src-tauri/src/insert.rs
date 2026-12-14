// Copyright © 2026 Mayank Singh. All rights reserved.
//! Window targeting, clipboard-preserving paste, selection capture.
use anyhow::{anyhow, Result};
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow, IsWindow};

pub fn foreground() -> isize { unsafe { GetForegroundWindow().0 as isize } }
pub fn window_alive(h: isize) -> bool { h != 0 && unsafe { IsWindow(Some(HWND(h as *mut _))).as_bool() } }
pub fn cursor_pos() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe { let _ = GetCursorPos(&mut p); }
    (p.x, p.y)
}

fn down(vk: VIRTUAL_KEY) -> bool { unsafe { (GetAsyncKeyState(vk.0 as i32) as u16) & 0x8000 != 0 } }

/// Wait until the user has physically released Ctrl/Alt/Shift/Win so our synthetic keys aren't altered.
fn wait_modifiers_up() {
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(1500)
        && [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].iter().any(|k| down(*k))
    {
        std::thread::sleep(Duration::from_millis(15));
    }
}

fn chord(letter: char) -> Result<()> {
    let mut e = Enigo::new(&Settings::default()).map_err(|e| anyhow!("keyboard: {e}"))?;
    e.key(Key::Control, Direction::Press).map_err(|e| anyhow!("{e}"))?;
    let r = e.key(Key::Unicode(letter), Direction::Click);
    e.key(Key::Control, Direction::Release).map_err(|e| anyhow!("{e}"))?;
    r.map_err(|e| anyhow!("{e}"))
}

/// Pastes `text` into the focused control of `target`, restoring the previous clipboard text afterwards.
/// Refuses if the foreground window is no longer the original target.
pub fn paste_text(text: &str, target: isize) -> Result<()> {
    if !window_alive(target) { return Err(anyhow!("Target window closed")); }
    wait_modifiers_up();
    if foreground() != target { return Err(anyhow!("Focus moved to another window")); }
    let mut cb = arboard::Clipboard::new().map_err(|e| anyhow!("Clipboard unavailable: {e}"))?;
    let saved = cb.get_text().ok();
    cb.set_text(text.to_string()).map_err(|e| anyhow!("Clipboard unavailable: {e}"))?;
    std::thread::sleep(Duration::from_millis(40));
    let r = chord('v');
    std::thread::sleep(Duration::from_millis(180)); // let the target read the clipboard first
    if let Some(s) = saved { let _ = cb.set_text(s); }
    r
}

/// Copies the current selection in the target window (Ctrl+C) and returns it; clipboard is restored.
pub fn capture_selection(target: isize) -> Result<Option<String>> {
    if foreground() != target { return Err(anyhow!("Focus moved to another window")); }
    wait_modifiers_up();
    let mut cb = arboard::Clipboard::new().map_err(|e| anyhow!("Clipboard unavailable: {e}"))?;
    let saved = cb.get_text().ok();
    let sentinel = format!("__riri_{}__", Instant::now().elapsed().as_nanos());
    cb.set_text(sentinel.clone()).ok();
    chord('c')?;
    let deadline = Instant::now() + Duration::from_millis(400);
    let mut got = None;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(25));
        if let Ok(t) = cb.get_text() { if t != sentinel { got = Some(t); break; } }
    }
    match saved { Some(s) => { let _ = cb.set_text(s); } None => { let _ = cb.clear(); } }
    Ok(got.filter(|s| !s.is_empty()))
}

pub fn copy_to_clipboard(text: &str) -> Result<()> {
    arboard::Clipboard::new().and_then(|mut c| c.set_text(text.to_string())).map_err(|e| anyhow!("{e}"))
}
