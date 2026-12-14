// Copyright © 2026 Mayank Singh. All rights reserved.
//! On-demand screenshots. Captures only when asked (never in the background): the monitor that holds
//! the window the user was working in, downscaled, saved as a PNG under <data>/screens.
use anyhow::{anyhow, Result};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, GetMonitorInfoW,
    MonitorFromWindow, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
    MONITORINFO, MONITOR_DEFAULTTOPRIMARY, SRCCOPY,
};

/// Longest side we send to Claude: sharp enough to read UI text, small enough to be quick.
const MAX_SIDE: u32 = 1800;

pub fn screens_dir() -> PathBuf { crate::config::data_dir().join("screens") }

/// Remove leftovers from earlier runs (screenshots are deleted after each request, this is the safety net).
pub fn clean_old() {
    if let Ok(rd) = std::fs::read_dir(screens_dir()) { for e in rd.flatten() { let _ = std::fs::remove_file(e.path()); } }
}

/// Capture the monitor containing `hwnd` (0 = primary). Returns the PNG path.
pub fn capture(hwnd: isize, n: usize) -> Result<PathBuf> {
    let dir = screens_dir();
    std::fs::create_dir_all(&dir)?;
    let (w, h, bgra) = grab(hwnd)?;
    let (rw, rh, rgb) = downscale(w, h, &bgra);
    let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let path = dir.join(format!("screen-{n}-{ts}.png"));
    write_png(&path, rw, rh, &rgb)?;
    Ok(path)
}

fn grab(hwnd: isize) -> Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let mon = MonitorFromWindow(HWND(hwnd as *mut _), MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(mon, &mut mi).as_bool() { return Err(anyhow!("could not read monitor size")); }
        let r = mi.rcMonitor;
        let (w, h) = ((r.right - r.left) as i32, (r.bottom - r.top) as i32);
        if w <= 0 || h <= 0 { return Err(anyhow!("empty monitor")); }

        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, HGDIOBJ(bmp.0));
        let blt = BitBlt(mem, 0, 0, w, h, Some(screen), r.left, r.top, SRCCOPY);

        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let lines = GetDIBits(mem, bmp, 0, h as u32, Some(buf.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);

        SelectObject(mem, old);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        blt.map_err(|e| anyhow!("screen copy failed: {e}"))?;
        if lines == 0 { return Err(anyhow!("could not read screen pixels")); }
        Ok((w as u32, h as u32, buf))
    }
}

/// Area-average downscale to MAX_SIDE; BGRA in, RGB out.
fn downscale(w: u32, h: u32, bgra: &[u8]) -> (u32, u32, Vec<u8>) {
    let scale = (MAX_SIDE as f32 / w.max(h) as f32).min(1.0);
    let (rw, rh) = (((w as f32 * scale).round() as u32).max(1), ((h as f32 * scale).round() as u32).max(1));
    let mut out = Vec::with_capacity((rw * rh * 3) as usize);
    for y in 0..rh {
        let (y0, y1) = ((y as u64 * h as u64 / rh as u64) as u32, (((y + 1) as u64 * h as u64 / rh as u64) as u32).max((y as u64 * h as u64 / rh as u64) as u32 + 1).min(h));
        for x in 0..rw {
            let x0 = (x as u64 * w as u64 / rw as u64) as u32;
            let x1 = (((x + 1) as u64 * w as u64 / rw as u64) as u32).max(x0 + 1).min(w);
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let i = ((yy * w + xx) * 4) as usize;
                    b += bgra[i] as u32; g += bgra[i + 1] as u32; r += bgra[i + 2] as u32; n += 1;
                }
            }
            let n = n.max(1);
            out.extend_from_slice(&[(r / n) as u8, (g / n) as u8, (b / n) as u8]);
        }
    }
    (rw, rh, out)
}

fn write_png(path: &Path, w: u32, h: u32, rgb: &[u8]) -> Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut enc = png::Encoder::new(file, w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    enc.write_header()?.write_image_data(rgb)?;
    Ok(())
}

/// Quick guess that a request is about what is on screen, so we can capture up front and save a round trip.
/// Claude can still ask for a screenshot itself when this misses.
pub fn looks_visual(prompt: &str) -> bool {
    let p = prompt.to_lowercase();
    ["screen", "looking at", "what am i", "this error", "this page", "this window", "this app", "this feature", "this button",
     "this screen", "this dialog", "on my display", "what is this", "what's this", "whats this", "how do i use this",
     "why am i getting", "what does this", "what's wrong here", "whats wrong here", "see this", "look at this", "on screen", "this document", "this email", "this message", "this tab", "this site", "this website", "this form", "this chat", "this video", "this image", "this photo"]
        .iter().any(|k| p.contains(k))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn downscale_keeps_aspect_and_colour() {
        // 4x2 solid blue (BGRA) -> max side 1800 means no upscaling
        let px: Vec<u8> = (0..8).flat_map(|_| [255u8, 0, 0, 255]).collect();
        let (w, h, rgb) = downscale(4, 2, &px);
        assert_eq!((w, h), (4, 2));
        assert_eq!(&rgb[0..3], &[0, 0, 255]);
        // big image shrinks to MAX_SIDE
        let big = vec![0u8; (3600 * 1800 * 4) as usize];
        let (w, h, _) = downscale(3600, 1800, &big);
        assert_eq!((w, h), (1800, 900));
    }
    #[test]
    fn visual_requests_detected() {
        assert!(looks_visual("what am I looking at"));
        assert!(looks_visual("why am I getting this error?"));
        assert!(!looks_visual("write a mail to my manager"));
    }
}
