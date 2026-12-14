// Copyright © 2026 Mayank Singh. All rights reserved.
//! Riri's long-term memory: `identity.md` (who Riri is) and `user.md` (what Riri knows about the user).
use crate::config::{atomic_write, data_dir};
use anyhow::{anyhow, Result};
use std::path::PathBuf;

const MAX_BYTES: usize = 16 * 1024;
const MAX_ENTRY: usize = 600;

const DEFAULT_IDENTITY: &str = "# Hey Computer\n\nI am Hey Computer, a calm, concise voice-first assistant on the user's Windows PC.\nI write what the user says, and when they say my name I help: writing, rewriting, research and small PC tasks.\nI never claim to have done something I haven't done. I ask when something is unclear.\n";
const DEFAULT_USER: &str = "# About the user\n\n(Hey Computer adds things here when you ask it to remember them.)\n";

fn path(name: &str) -> PathBuf { data_dir().join(name) }

fn read_or_create(name: &str, default: &str) -> String {
    let p = path(name);
    match std::fs::read_to_string(&p) {
        Ok(s) => s,
        Err(_) => { let _ = atomic_write(&p, default); default.to_string() }
    }
}

pub fn identity() -> String { read_or_create("identity.md", DEFAULT_IDENTITY) }
pub fn user() -> String { read_or_create("user.md", DEFAULT_USER) }

/// Append one remembered fact to user.md. Single line, size-limited, no markdown headings.
pub fn remember(entry: &str) -> Result<()> {
    let clean: String = entry.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_start_matches(['#', '-', '*', ' ']).to_string();
    if clean.is_empty() { return Err(anyhow!("nothing to remember")); }
    if clean.chars().count() > MAX_ENTRY { return Err(anyhow!("memory entry too long")); }
    let mut cur = user();
    if cur.contains(&format!("- {clean}\n")) { return Ok(()); }
    if !cur.ends_with('\n') { cur.push('\n'); }
    cur.push_str(&format!("- {clean}\n"));
    if cur.len() > MAX_BYTES { return Err(anyhow!("memory is full; clear some entries in Settings")); }
    atomic_write(&path("user.md"), &cur)
}

pub fn save_file(name: &str, content: &str) -> Result<()> {
    if name != "identity.md" && name != "user.md" { return Err(anyhow!("unknown memory file")); }
    if content.len() > MAX_BYTES { return Err(anyhow!("file too large")); }
    atomic_write(&path(name), content)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remember_cleans_and_dedups() {
        let _g = crate::config::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("riri-mem-{}", std::process::id()));
        std::env::set_var("RIRI_DATA_DIR", &dir);
        remember("  ## likes   tea ").unwrap();
        remember("likes tea").unwrap();
        let u = user();
        assert_eq!(u.matches("likes tea").count(), 1);
        assert!(remember("").is_err());
        assert!(save_file("../x", "y").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
