// Copyright © 2026 Mayank Singh. All rights reserved.
//! Local history of what you said and what happened (one JSON object per line in `history.jsonl`).
use crate::config::data_dir;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;

const MAX_KEEP: usize = 500;
const ROTATE_BYTES: u64 = 1_500_000;
/// A pause this long starts a fresh conversation (like opening a new chat).
const IDLE_NEW_CONV_SECS: u64 = 3 * 3600;
/// How much of the conversation Claude gets to see each time.
const CONTEXT_ENTRIES: usize = 14;
const CONTEXT_CHARS: usize = 600;

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Entry {
    pub ts: u64,
    /// "dictation" or "ask"
    pub kind: String,
    pub heard: String,
    pub result: String,
    pub ok: bool,
    /// Conversation this belongs to (start time of the conversation); 0 for entries from before conversations existed.
    #[serde(default)]
    pub conv: u64,
}

fn path() -> PathBuf { data_dir().join("history.jsonl") }
fn conv_path() -> PathBuf { data_dir().join("conversation.json") }
pub fn log_path() -> PathBuf { path() }

fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

#[derive(Serialize, Deserialize, Default)]
struct ConvState { id: u64, last: u64 }

/// The conversation we are in right now. Continues until you start a new one or go quiet for a few hours.
fn current_conv(touch: bool) -> u64 {
    let t = now();
    let mut st: ConvState = std::fs::read_to_string(conv_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    if st.id == 0 || t.saturating_sub(st.last) > IDLE_NEW_CONV_SECS { st = ConvState { id: t, last: t }; }
    if touch { st.last = t; }
    if let Ok(j) = serde_json::to_string(&st) { let _ = crate::config::atomic_write(&conv_path(), &j); }
    st.id
}

/// Start over: later requests no longer see what was said before (the log keeps everything).
pub fn new_conversation() {
    let t = now();
    let prev: ConvState = std::fs::read_to_string(conv_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    // ids are start times; never reuse one, even if two conversations start in the same second
    let id = t.max(prev.id + 1);
    if let Ok(j) = serde_json::to_string(&ConvState { id, last: t }) { let _ = crate::config::atomic_write(&conv_path(), &j); }
}

fn ago(secs: u64) -> String {
    match secs { 0..=59 => "just now".into(), 60..=3599 => format!("{} min ago", secs / 60), _ => format!("{} h ago", secs / 3600) }
}

/// The recent part of this conversation, written for Claude to read as its memory of what happened.
pub fn context() -> String {
    let conv = current_conv(false);
    let t = now();
    let mut items: Vec<Entry> = list(400).into_iter().filter(|e| e.conv == conv).take(CONTEXT_ENTRIES).collect();
    if items.is_empty() { return String::new(); }
    items.reverse();
    let clip = |s: &str| { let s = s.trim(); if s.chars().count() > CONTEXT_CHARS { format!("{}…", s.chars().take(CONTEXT_CHARS).collect::<String>()) } else { s.to_string() } };
    let mut out = String::from("CONVERSATION SO FAR (oldest first). This is your memory of what you and the user already did together in this conversation:\n");
    for e in items {
        let what = if e.kind == "ask" { "You did/said" } else { "User dictated (typed as text)" };
        out.push_str(&format!("[{}] User said: {}\n[{}] {}{}: {}\n", ago(t.saturating_sub(e.ts)), clip(&e.heard), ago(t.saturating_sub(e.ts)), what, if e.ok { "" } else { " (failed)" }, clip(&e.result)));
    }
    out.push_str(&format!("(Older interactions are in the log {} — one JSON object per line with ts, kind, heard, result. Search it only if the user refers to something not shown above.)\n\n", path().display()));
    out
}

pub fn add(kind: &str, heard: &str, result: &str, ok: bool) {
    let ts = now();
    let e = Entry { ts, kind: kind.into(), heard: heard.into(), result: result.into(), ok, conv: current_conv(true) };
    let Ok(line) = serde_json::to_string(&e) else { return };
    let _ = std::fs::create_dir_all(data_dir());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path()) { let _ = writeln!(f, "{line}"); }
    if std::fs::metadata(path()).map(|m| m.len() > ROTATE_BYTES).unwrap_or(false) {
        let keep = list(MAX_KEEP);
        let body: String = keep.iter().rev().filter_map(|e| serde_json::to_string(e).ok()).map(|l| l + "\n").collect();
        let _ = crate::config::atomic_write(&path(), &body);
    }
}

/// Newest first.
pub fn list(limit: usize) -> Vec<Entry> {
    let text = std::fs::read_to_string(path()).unwrap_or_default();
    text.lines().rev().filter_map(|l| serde_json::from_str::<Entry>(l).ok()).take(limit).collect()
}

pub fn clear() { let _ = std::fs::remove_file(path()); }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn add_list_clear() {
        let _g = crate::config::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("riri-hist-{}", std::process::id()));
        std::env::set_var("RIRI_DATA_DIR", &dir);
        add("dictation", "hello there", "Hello there.", true);
        add("ask", "write a mail", "Dear boss,\n...", true);
        let l = list(10);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].kind, "ask");
        assert_eq!(l[0].conv, l[1].conv);
        assert!(context().contains("write a mail"));
        new_conversation();
        assert!(context().is_empty());
        clear();
        assert!(list(10).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
