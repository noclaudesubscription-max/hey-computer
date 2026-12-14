// Copyright © 2026 Mayank Singh. All rights reserved.
//! What the user is looking at right now (app, window title, and the folder if it is File Explorer).
//! Sent fresh with every request so "this folder" / "here" never resolves to something from earlier.
use std::process::Command;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowTextW, GetWindowThreadProcessId};

fn title_of(hwnd: isize) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(HWND(hwnd as *mut _), &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn exe_of(hwnd: isize) -> String {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid));
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_FORMAT(0), PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        if !ok { return String::new(); }
        String::from_utf16_lossy(&buf[..len as usize])
    }
}

/// The folder a File Explorer window is showing (None for other windows or special locations like "This PC").
fn explorer_folder(hwnd: isize) -> Option<String> {
    let script = "$h=[int64]$env:HC_HWND; $w=(New-Object -ComObject Shell.Application).Windows() | Where-Object { $_.HWND -eq $h } | Select-Object -First 1; \
        if($w){ $p=$w.Document.Folder.Self.Path; if($p){$p} }";
    let mut c = Command::new("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-Command", script]).env("HC_HWND", hwnd.to_string());
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
    let out = c.output().ok()?;
    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if p.is_empty() || p.starts_with("::") { None } else { Some(p) }
}

/// A short block for Claude describing the window the user was in when they pressed the key.
pub fn describe(hwnd: isize) -> String {
    if hwnd == 0 { return String::new(); }
    let exe = exe_of(hwnd);
    let name = exe.rsplit('\\').next().unwrap_or("").to_string();
    let title = title_of(hwnd);
    if name.is_empty() && title.is_empty() { return String::new(); }
    let mut s = format!("ACTIVE WINDOW right now (read fresh when the user pressed the key): app \"{name}\", title \"{title}\"");
    if name.eq_ignore_ascii_case("explorer.exe") {
        match explorer_folder(hwnd) {
            Some(p) => s.push_str(&format!(", showing the folder \"{p}\"")),
            None => s.push_str(", (a special location, not a normal folder)"),
        }
    }
    s.push_str(".\nFor \"this folder\", \"here\", \"this window/page/app/file\" or anything about where the user is now, use THIS (and a fresh screenshot if needed), never a location from the earlier conversation.\n\n");
    s
}
