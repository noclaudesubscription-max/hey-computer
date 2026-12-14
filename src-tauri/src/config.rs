// Copyright © 2026 Mayank Singh. All rights reserved.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Root of all Riri runtime data (settings, memory, models, logs, webview cache).
pub fn data_dir() -> PathBuf {
    std::env::var_os("RIRI_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"D:\Claude Code\RIri Data"))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    /// "push" (hold to talk) or "toggle"
    pub mode: String,
    pub shortcut: String,
    pub agent_shortcut: String,
    pub cancel_key: String,
    pub microphone: Option<String>,
    pub model_dir: String,
    pub claude_path: Option<String>,
    pub agent_timeout_secs: u64,
    pub web_access: bool,
    pub accent: String,
    pub success_ms: u64,
    pub debug: bool,
    /// Inference preference: "auto" | "cpu" | "gpu" (only cpu implemented so far)
    pub inference: String,
    pub vocabulary: Vec<(String, String)>,
    pub autostart: bool,
    pub history: bool,
    /// Let Claude do PC tasks itself with its own tools (files, commands, apps, clipboard). Off = answers only.
    pub pc_control: bool,
    /// Let Claude ask for a screenshot of the screen when a request needs visual context.
    pub screen_awareness: bool,
    pub onboarded: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: "push".into(),
            shortcut: "Ctrl+Alt+Space".into(),
            agent_shortcut: "Ctrl+Alt+R".into(),
            cancel_key: "Escape".into(),
            microphone: None,
            model_dir: data_dir().join("models").join("parakeet-unified-int8").to_string_lossy().into_owned(),
            claude_path: None,
            agent_timeout_secs: 600,
            web_access: true,
            accent: "#7c5cff".into(),
            success_ms: 1400,
            debug: false,
            inference: "auto".into(),
            vocabulary: vec![],
            autostart: false,
            history: true,
            pc_control: true,
            screen_awareness: true,
            onboarded: false,
        }
    }
}

fn settings_path() -> PathBuf { data_dir().join("settings.json") }

impl Settings {
    pub fn load() -> Self {
        std::fs::read_to_string(settings_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) -> anyhow::Result<()> {
        atomic_write(&settings_path(), &serde_json::to_string_pretty(self)?)
    }
}

/// Write via temp file + rename so a crash never leaves a half-written file.
pub fn atomic_write(path: &std::path::Path, content: &str) -> anyhow::Result<()> {
    if let Some(p) = path.parent() { std::fs::create_dir_all(p)?; }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, content)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Tests that change RIRI_DATA_DIR must not run at the same time.
#[cfg(test)]
pub static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
