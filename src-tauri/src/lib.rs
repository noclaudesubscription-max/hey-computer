// Copyright © 2026 Mayank Singh. All rights reserved.
mod agent;
mod asr;
mod activewin;
mod audio;
mod config;
mod history;
mod insert;
mod memory;
mod overlay;
mod screen;
mod wake;

/// Tiny file logger -> <data>/logs/riri.log (only warn+ unless debug is on).
struct FileLog;
static LOGGER: FileLog = FileLog;
impl log::Log for FileLog {
    fn enabled(&self, _: &log::Metadata) -> bool { true }
    fn log(&self, r: &log::Record) {
        use std::io::Write;
        let dir = config::data_dir().join("logs");
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("riri.log")) {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let _ = writeln!(f, "{t} {} {}", r.level(), r.args());
        }
    }
    fn flush(&self) {}
}

use asr::{ParakeetEngine, SpeechEngine};
use config::Settings;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum Phase { Idle, Recording, Transcribing, Agent, Approval, Inserting }

#[derive(Clone, Serialize)]
pub struct Status { pub phase: String, pub message: String, pub level: String }

pub struct Core {
    pub settings: RwLock<Settings>,
    phase: Mutex<Phase>,
    req: AtomicU64,
    recorder: Mutex<Option<audio::Recorder>>,
    target: Mutex<isize>,
    engine: Mutex<Option<Arc<dyn SpeechEngine + Sync>>>,
    pub enabled: AtomicBool,
    /// Set when the agent shortcut started this recording: transcript goes to Claude even without "Hey Computer".
    force_agent: AtomicBool,
    /// (kind, heard) of the request in flight, for the history log.
    last_heard: Mutex<(String, String)>,
    /// An action is waiting for a spoken yes/no; the sender releases the waiting thread.
    pending: Mutex<Option<std::sync::mpsc::Sender<bool>>>,
    /// One speech-to-text pass at a time (live preview and final transcript share the engine).
    asr_lock: Mutex<()>,
}

impl Core {
    fn new() -> Self {
        let s = Settings::load();
        let en = s.enabled;
        Core {
            settings: RwLock::new(s),
            phase: Mutex::new(Phase::Idle),
            req: AtomicU64::new(0),
            recorder: Mutex::new(None),
            target: Mutex::new(0),
            engine: Mutex::new(None),
            enabled: AtomicBool::new(en),
            force_agent: AtomicBool::new(false),
            last_heard: Mutex::new((String::new(), String::new())),
            pending: Mutex::new(None),
            asr_lock: Mutex::new(()),
        }
    }
    fn set_phase(&self, p: Phase) { *self.phase.lock().unwrap() = p; }
    fn phase(&self) -> Phase { *self.phase.lock().unwrap() }
}

fn emit(app: &AppHandle, phase: &str, message: &str, level: &str) {
    log::info!("[status] {phase}: {message}");
    // Finished results hold still and can be clicked away; everything else follows the cursor click-through.
    overlay::set_interactive(app, matches!(phase, "Completed" | "Failed") && !message.is_empty());
    if phase == "Idle" {
        // let the frontend fade out before hiding
        let a = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            if core(&a).phase() == Phase::Idle { overlay::set_visible(&a, false); }
        });
    } else {
        overlay::set_visible(app, true);
    }
    let _ = app.emit("riri-status", Status { phase: phase.into(), message: message.into(), level: level.into() });
}

fn core(app: &AppHandle) -> Arc<Core> { app.state::<Arc<Core>>().inner().clone() }

/// Back to idle after showing a final message for `ms`, unless a newer request started.
fn finish_later(app: &AppHandle, req: u64, phase: &str, msg: &str, level: &str, ms: u64) {
    let c = core(app);
    emit(app, phase, msg, level);
    c.set_phase(Phase::Idle);
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        let c = core(&app);
        if c.req.load(Ordering::SeqCst) == req && c.phase() == Phase::Idle { emit(&app, "Idle", "", "info"); }
    });
}

fn ensure_engine(app: &AppHandle) -> anyhow::Result<Arc<dyn SpeechEngine + Sync>> {
    let c = core(app);
    let mut g = c.engine.lock().unwrap();
    if let Some(e) = g.as_ref() { return Ok(e.clone()); }
    let s = c.settings.read().unwrap().clone();
    let e: Arc<dyn SpeechEngine + Sync> = Arc::new(ParakeetEngine::load(&s.model_dir, "cpu")?);
    *g = Some(e.clone());
    Ok(e)
}

fn start_recording(app: &AppHandle) {
    let c = core(app);
    if !c.enabled.load(Ordering::SeqCst) || !matches!(c.phase(), Phase::Idle | Phase::Approval) { return; }
    let mic = c.settings.read().unwrap().microphone.clone();
    match audio::Recorder::start(mic.as_deref()) {
        Ok(r) => {
            let req = c.req.fetch_add(1, Ordering::SeqCst) + 1;
            *c.target.lock().unwrap() = insert::foreground();
            *c.recorder.lock().unwrap() = Some(r);
            c.set_phase(Phase::Recording);
            emit(app, "Recording", "Listening...", "info");
            let cancel = c.settings.read().unwrap().cancel_key.clone();
            if let Ok(sc) = cancel.parse::<Shortcut>() { let _ = app.global_shortcut().register(sc); }
            let a = app.clone();
            std::thread::spawn(move || {
                let c = core(&a);
                while c.req.load(Ordering::SeqCst) == req && c.phase() == Phase::Recording {
                    let lvl = c.recorder.lock().unwrap().as_ref().map(|r| r.level()).unwrap_or(0.0);
                    let _ = a.emit("riri-level", lvl);
                    std::thread::sleep(Duration::from_millis(50));
                }
            });
            // live preview: re-read the audio so far every moment and show the words as they are spoken
            let _ = app.emit("riri-partial", "");
            let a = app.clone();
            std::thread::spawn(move || {
                let c = core(&a);
                let mut last_len = 0usize;
                loop {
                    std::thread::sleep(Duration::from_millis(600));
                    if c.req.load(Ordering::SeqCst) != req || c.phase() != Phase::Recording { break; }
                    let Some(samples) = c.recorder.lock().unwrap().as_ref().map(|r| r.snapshot()) else { break };
                    // skip tiny/new-less clips, and very long ones (the final pass handles those)
                    if samples.len() < 9_600 || samples.len() > 16_000 * 25 || samples.len() < last_len + 4_000 || !audio::has_speech(&samples) { continue; }
                    let Some(engine) = c.engine.lock().unwrap().clone() else { continue };
                    let guard = c.asr_lock.lock().unwrap();
                    if c.req.load(Ordering::SeqCst) != req || c.phase() != Phase::Recording { break; }
                    let text = engine.transcribe(&samples);
                    drop(guard);
                    if c.req.load(Ordering::SeqCst) != req || c.phase() != Phase::Recording { break; }
                    if let Ok(t) = text { last_len = samples.len(); let _ = a.emit("riri-partial", t); }
                }
            });
            // warm the model while the user speaks
            let a = app.clone();
            std::thread::spawn(move || { if let Err(e) = ensure_engine(&a) { log::warn!("model load: {e}"); } });
        }
        Err(e) => finish_later(app, c.req.load(Ordering::SeqCst), "Failed", &format!("Mic: {e}"), "error", 2500),
    }
}

fn unregister_cancel(app: &AppHandle) {
    let cancel = core(app).settings.read().unwrap().cancel_key.clone();
    if let Ok(sc) = cancel.parse::<Shortcut>() { let _ = app.global_shortcut().unregister(sc); }
}

fn stop_recording(app: &AppHandle) {
    let c = core(app);
    if c.phase() != Phase::Recording { return; }
    let Some(rec) = c.recorder.lock().unwrap().take() else { return };
    let req = c.req.load(Ordering::SeqCst);
    c.set_phase(Phase::Transcribing);
    emit(app, "Transcribing", "Transcribing...", "info");
    let app = app.clone();
    std::thread::spawn(move || process(&app, req, rec.finish()));
}

pub fn cancel(app: &AppHandle) {
    let c = core(app);
    let was = c.phase();
    if was == Phase::Idle { return; }
    let req = c.req.fetch_add(1, Ordering::SeqCst) + 1;
    c.force_agent.store(false, Ordering::SeqCst);
    if let Some(tx) = c.pending.lock().unwrap().take() { let _ = tx.send(false); }
    if let Some(r) = c.recorder.lock().unwrap().take() { r.cancel(); }
    unregister_cancel(app);
    finish_later(app, req, "Cancelled", "Cancelled", "warn", 900);
}

fn hist(app: &AppHandle, result: &str, ok: bool) {
    let c = core(app);
    if !c.settings.read().unwrap().history { return; }
    let (kind, heard) = c.last_heard.lock().unwrap().clone();
    history::add(&kind, &heard, result, ok);
}

fn current(app: &AppHandle, req: u64) -> bool { core(app).req.load(Ordering::SeqCst) == req }

fn process(app: &AppHandle, req: u64, samples: Vec<f32>) {
    let c = core(app);
    unregister_cancel(app);
    let waiting = c.pending.lock().unwrap().is_some();
    if waiting && !audio::has_speech(&samples) {
        c.set_phase(Phase::Approval);
        return emit(app, "Approval", "I didn't hear anything. Hold the talk key and say yes or no.", "warn");
    }
    if !audio::has_speech(&samples) { return finish_later(app, req, "Idle", "No speech detected", "warn", 1200); }
    let text = match ensure_engine(app).and_then(|e| { let _g = c.asr_lock.lock().unwrap(); e.transcribe(&samples) }) {
        Ok(t) => t,
        Err(e) => return finish_later(app, req, "Failed", &format!("Speech: {e}"), "error", 3000),
    };
    if !current(app, req) { return; }
    let text = apply_vocabulary(&text, &c.settings.read().unwrap().vocabulary);
    if waiting {
        c.force_agent.store(false, Ordering::SeqCst);
        match parse_yes_no(&text) {
            Some(v) => {
                if let Some(tx) = c.pending.lock().unwrap().take() { let _ = tx.send(v); }
                c.set_phase(Phase::Agent);
                emit(app, "Agent", if v { "Approved" } else { "Not approved" }, "info");
            }
            None => {
                c.set_phase(Phase::Approval);
                emit(app, "Approval", &format!("Heard “{text}”. Hold the talk key and say yes or no."), "warn");
            }
        }
        return;
    }
    let target = *c.target.lock().unwrap();
    let force = c.force_agent.swap(false, Ordering::SeqCst);
    if c.settings.read().unwrap().debug { log::info!("[heard] force_agent={force} text={text:?} route={:?}", wake::route(&text)); }
    let route = match (wake::route(&text), force) {
        (wake::Route::Dictation(t), true) => wake::Route::Agent(t),
        (wake::Route::AgentNoPrompt, _) if force => wake::Route::AgentNoPrompt,
        (r, _) => r,
    };
    *c.last_heard.lock().unwrap() = (if matches!(route, wake::Route::Agent(_) | wake::Route::AgentNoPrompt) { "ask" } else { "dictation" }.into(), text.clone());
    match route {
        wake::Route::Empty => finish_later(app, req, "Idle", "No speech detected", "warn", 1200),
        wake::Route::Dictation(t) => insert_result(app, req, &t, target),
        wake::Route::AgentNoPrompt => finish_later(app, req, "Idle", "Go ahead, I'm listening", "info", 1500),
        wake::Route::Agent(prompt) => run_agent(app, req, &prompt, target),
    }
}

fn apply_vocabulary(text: &str, vocab: &[(String, String)]) -> String {
    let mut out = text.to_string();
    for (from, to) in vocab { if !from.is_empty() { out = out.replace(from.as_str(), to); } }
    out
}

fn insert_result(app: &AppHandle, req: u64, text: &str, target: isize) {
    let c = core(app);
    c.set_phase(Phase::Inserting);
    emit(app, "Inserting", "Inserting text...", "info");
    let ms = c.settings.read().unwrap().success_ms;
    match insert::paste_text(text, target) {
        Ok(()) => { hist(app, text, true); finish_later(app, req, "Completed", "Done!", "success", ms) }
        Err(e) => {
            hist(app, &format!("{text}\n[not inserted: {e}; copied to clipboard]"), false);
            let _ = insert::copy_to_clipboard(text);
            finish_later(app, req, "Failed", &format!("{e} - copied to clipboard"), "warn", 3500);
        }
    }
}

const MAX_SHOTS: usize = 4;

/// Hide our own overlay so it isn't in the picture, then capture the monitor the user was working on.
fn take_screenshot(app: &AppHandle, target: isize, n: usize) -> anyhow::Result<std::path::PathBuf> {
    overlay::set_visible(app, false);
    std::thread::sleep(Duration::from_millis(150));
    screen::capture(target, n)
}

fn run_agent(app: &AppHandle, req: u64, prompt: &str, target: isize) {
    let c = core(app);
    c.set_phase(Phase::Agent);
    emit(app, "Agent", "On it!", "info");
    let settings = c.settings.read().unwrap().clone();
    let low = prompt.to_lowercase();
    if ["new conversation", "new chat", "start over", "forget this conversation", "forget our conversation", "clear the conversation", "reset the conversation"].iter().any(|k| low.contains(k)) {
        history::new_conversation();
        hist(app, "Started a new conversation", true);
        return finish_later(app, req, "Completed", "Started a new conversation", "success", 2000);
    }
    // Only touch the clipboard/selection when the request refers to existing text.
    let wants_sel = ["selected", "selection", "this text", "rewrite", "rephrase", "proofread", "shorten", "summarize", "summarise",
        "translate", "fix this", "improve", "make this", "make it", "polish", "expand this"].iter().any(|k| low.contains(k));
    let selection = if wants_sel { insert::capture_selection(target).ok().flatten() } else { None };
    let researching = settings.web_access && ["search", "research", "look up", "latest", "news", "find out", "google"].iter().any(|k| low.contains(k));
    let a = app.clone();
    let cancelled = move || !current(&a, req);
    // Screens captured for this request only; deleted as soon as it finishes.
    let mut shots: Vec<std::path::PathBuf> = vec![];
    let screen_ok = settings.screen_awareness;
    if screen_ok && screen::looks_visual(prompt) {
        emit(app, "Agent", "Looking at your screen...", "info");
        match take_screenshot(app, target, 1) { Ok(p) => shots.push(p), Err(e) => log::warn!("screenshot: {e}") }
    }
    emit(app, "Agent", if !shots.is_empty() { "Analyzing your screen..." } else if researching { "Researching..." } else { "Thinking..." }, "info");
    // The conversation so far (like a Claude chat): recent turns go in with every request.
    // Fresh every time: where the user is right now. The conversation only says what happened earlier.
    let context = format!("{}{}", activewin::describe(target), if settings.history { history::context() } else { String::new() });
    let mut prompt_now = prompt.to_string();
    let mut approved = false;
    let outcome = loop {
        let a2 = app.clone();
        let progress = move |m: &str| { if current(&a2, req) { emit(&a2, "Agent", m, "info"); } };
        let o = agent::run(&settings, &prompt_now, selection.as_deref(), &shots, &context, &cancelled, &progress);
        match o {
            Ok(agent::Outcome::NeedScreen(_)) if screen_ok && shots.len() < MAX_SHOTS && current(app, req) => {
                emit(app, "Agent", "Looking at your screen...", "info");
                match take_screenshot(app, target, shots.len() + 1) {
                    Ok(p) => shots.push(p),
                    Err(e) => break Err(anyhow::anyhow!("Couldn't capture the screen: {e}")),
                }
                emit(app, "Agent", "Analyzing your screen...", "info");
            }
            Ok(agent::Outcome::NeedScreen(_)) => break Err(anyhow::anyhow!("I can't look at the screen right now (screen awareness is off or the limit was reached)")),
            // Claude decided this is risky or very complicated: ask by voice, then let it continue.
            Ok(agent::Outcome::Approval(q)) if !approved && current(app, req) => {
                if await_voice_approval(app, &q) {
                    approved = true;
                    prompt_now = format!("{prompt}\n\n[The user approved this by voice: {q}. Go ahead and do it, then report.]");
                    emit(app, "Agent", "On it!", "info");
                } else {
                    break Ok(agent::Outcome::Done("Okay, I won't do that.".into()));
                }
            }
            Ok(agent::Outcome::Approval(_)) => break Err(anyhow::anyhow!("Claude asked for approval again; stopping")),
            other => break other,
        }
    };
    for p in &shots { let _ = std::fs::remove_file(p); }
    if !shots.is_empty() { c.last_heard.lock().unwrap().1.push_str(" [used screenshot]"); }
    if !current(app, req) { return; }
    match outcome {
        Ok(agent::Outcome::InsertText(t)) => insert_result(app, req, &t, target),
        Ok(agent::Outcome::CopyText(t)) => match insert::copy_to_clipboard(&t) {
            Ok(()) => { hist(app, &t, true); finish_later(app, req, "Completed", &format!("Copied to clipboard ({} characters)", t.chars().count()), "success", 2500) }
            Err(e) => { hist(app, &e.to_string(), false); finish_later(app, req, "Failed", &format!("Couldn't copy: {e}"), "error", 4000) }
        },
        Ok(agent::Outcome::ReplaceText(t)) => {
            if selection.is_none() { return finish_later(app, req, "Failed", "Nothing was selected to replace", "warn", 2500); }
            insert_result(app, req, &t, target)
        }
        Ok(agent::Outcome::Done(m)) | Ok(agent::Outcome::Info(m)) => {
            hist(app, &m, true);
            // long answers stay up long enough to read
            let ms = (2000 + m.chars().count() as u64 * 30).min(12_000);
            finish_later(app, req, "Completed", &m, "success", ms)
        }
        Ok(agent::Outcome::Approval(_)) => finish_later(app, req, "Failed", "Approval was not completed", "error", 3000),
        Ok(agent::Outcome::NeedScreen(_)) => finish_later(app, req, "Failed", "I couldn't look at the screen", "error", 3000),
        Err(e) => { hist(app, &e.to_string(), false); finish_later(app, req, "Failed", &e.to_string(), "error", 4000) }
    }
}

/// Spoken confirmation: the question stays on screen; the user holds the talk key and says yes or no.
fn parse_yes_no(text: &str) -> Option<bool> {
    let t = text.to_lowercase();
    let words: Vec<String> = t.split_whitespace().map(|w| w.chars().filter(|c| c.is_alphanumeric()).collect()).collect();
    const NO: &[&str] = &["no", "nope", "nah", "cancel", "stop", "dont", "never", "negative", "deny", "denied"];
    const YES: &[&str] = &["yes", "yeah", "yep", "yup", "sure", "ok", "okay", "confirm", "confirmed", "approve", "approved",
        "proceed", "go", "continue", "correct", "affirmative", "please", "do", "create", "make", "open", "launch", "run",
        "start", "fine", "good", "right", "alright", "absolutely", "definitely", "thanks"];
    if words.iter().any(|w| NO.contains(&w.as_str())) { return Some(false); }
    if words.iter().any(|w| YES.contains(&w.as_str())) { return Some(true); }
    None
}

fn await_voice_approval(app: &AppHandle, question: &str) -> bool {
    let c = core(app);
    let (tx, rx) = std::sync::mpsc::channel();
    *c.pending.lock().unwrap() = Some(tx);
    c.set_phase(Phase::Approval);
    emit(app, "Approval", &format!("{question}\nHold the talk key and say “yes” or “no”."), "warn");
    let ok = rx.recv_timeout(Duration::from_secs(45)).unwrap_or(false);
    *c.pending.lock().unwrap() = None;
    ok
}

fn on_shortcut(app: &AppHandle, sc: &Shortcut, state: ShortcutState) {
    let c = core(app);
    if c.settings.read().unwrap().debug { log::info!("[key] {:?} {:?}", sc, state); }
    let (main, cancel_key, agent_key) = {
        let s = c.settings.read().unwrap();
        (s.shortcut.parse::<Shortcut>().ok(), s.cancel_key.parse::<Shortcut>().ok(), s.agent_shortcut.parse::<Shortcut>().ok())
    };
    if Some(*sc) == cancel_key { if state == ShortcutState::Pressed { cancel(app); } return; }
    let is_agent = Some(*sc) == agent_key;
    if Some(*sc) != main && !is_agent { return; }
    if is_agent && state == ShortcutState::Pressed && c.phase() == Phase::Idle { c.force_agent.store(true, Ordering::SeqCst); }
    let toggle = c.settings.read().unwrap().mode == "toggle";
    match (state, toggle) {
        (ShortcutState::Pressed, false) => start_recording(app),
        (ShortcutState::Released, false) => stop_recording(app),
        (ShortcutState::Pressed, true) => if c.phase() == Phase::Recording { stop_recording(app) } else { start_recording(app) },
        _ => {}
    }
}

// ---- commands used by the settings UI ----

static SHORTCUT_ERR: Mutex<String> = Mutex::new(String::new());

fn register_shortcuts(app: &AppHandle) -> Result<(), String> {
    let r = register_shortcuts_inner(app);
    *SHORTCUT_ERR.lock().unwrap() = r.clone().err().unwrap_or_default();
    r
}

fn register_shortcuts_inner(app: &AppHandle) -> Result<(), String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let s = core(app).settings.read().unwrap().clone();
    let main: Shortcut = s.shortcut.parse().map_err(|e| format!("Invalid shortcut '{}': {e}", s.shortcut))?;
    // Already-registered means it is ours and active, so that is fine.
    if !gs.is_registered(main) {
        gs.register(main).map_err(|e| format!("Could not register {}: {e} (maybe used by another app)", s.shortcut))?;
    }
    if !s.agent_shortcut.is_empty() && s.agent_shortcut != s.shortcut {
        let ag: Shortcut = s.agent_shortcut.parse().map_err(|e| format!("Invalid agent shortcut: {e}"))?;
        if !gs.is_registered(ag) {
            gs.register(ag).map_err(|e| format!("Could not register {}: {e}", s.agent_shortcut))?;
        }
    }
    Ok(())
}

fn set_autostart(on: bool) {
    let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let mut c = std::process::Command::new("reg");
    if on { c.args(["add", key, "/v", "Riri", "/t", "REG_SZ", "/d", &format!("\"{exe}\""), "/f"]); }
    else { c.args(["delete", key, "/v", "Riri", "/f"]); }
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
    let _ = c.output();
}

#[derive(Serialize)]
struct Info { shortcut_error: String, model_ready: bool, claude_found: bool, data_dir: String, enabled: bool, version: String }

#[tauri::command]
fn get_settings(app: AppHandle) -> Settings { core(&app).settings.read().unwrap().clone() }

#[tauri::command]
fn save_settings(app: AppHandle, settings: Settings) -> Result<(), String> {
    let c = core(&app);
    let (old_auto, old_model) = { let s = c.settings.read().unwrap(); (s.autostart, s.model_dir.clone()) };
    settings.save().map_err(|e| e.to_string())?;
    if old_model != settings.model_dir { *c.engine.lock().unwrap() = None; }
    if old_auto != settings.autostart { set_autostart(settings.autostart); }
    c.enabled.store(settings.enabled, Ordering::SeqCst);
    *c.settings.write().unwrap() = settings;
    register_shortcuts(&app)
}

#[tauri::command]
fn app_info(app: AppHandle) -> Info {
    let c = core(&app);
    let s = c.settings.read().unwrap().clone();
    let claude = s.claude_path.clone().filter(|p| !p.is_empty()).map(|p| std::path::Path::new(&p).exists()).unwrap_or(false)
        || std::env::var_os("USERPROFILE").map(|h| std::path::Path::new(&h).join(".local/bin/claude.exe").exists()).unwrap_or(false);
    Info { shortcut_error: SHORTCUT_ERR.lock().unwrap().clone(), model_ready: asr::model_files_present(&s.model_dir), claude_found: claude, data_dir: config::data_dir().to_string_lossy().into_owned(),
        enabled: c.enabled.load(Ordering::SeqCst), version: env!("CARGO_PKG_VERSION").into() }
}

#[tauri::command]
fn list_mics() -> Vec<String> { audio::list_input_devices() }

#[tauri::command]
fn get_memory() -> (String, String) { (memory::identity(), memory::user()) }

#[tauri::command]
fn save_memory(name: String, content: String) -> Result<(), String> { memory::save_file(&name, &content).map_err(|e| e.to_string()) }

#[tauri::command]
fn read_log() -> String {
    let t = std::fs::read_to_string(config::data_dir().join("logs").join("riri.log")).unwrap_or_default();
    let lines: Vec<&str> = t.lines().collect();
    lines[lines.len().saturating_sub(200)..].join("\n")
}

/// Records 2 s and reports the loudness, so the user can confirm the mic works.
#[tauri::command]
async fn test_microphone(app: AppHandle) -> Result<f32, String> {
    let mic = core(&app).settings.read().unwrap().microphone.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let r = audio::Recorder::start(mic.as_deref()).map_err(|e| e.to_string())?;
        std::thread::sleep(Duration::from_millis(2000));
        let peak = r.finish().iter().fold(0f32, |m, s| m.max(s.abs()));
        Ok(peak)
    }).await.map_err(|e| e.to_string())?
}

/// One real (tiny) Claude call to prove the CLI is installed and signed in.
#[tauri::command]
async fn test_claude(app: AppHandle) -> Result<String, String> {
    let s = core(&app).settings.read().unwrap().clone();
    tauri::async_runtime::spawn_blocking(move || {
        agent::run(&s, "Connection test. Reply with type clarification and message \"Connected\".", None, &[], "", &|| false, &|_| {})
            .map(|o| format!("{o:?}")).map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn get_history(limit: Option<usize>) -> Vec<history::Entry> { history::list(limit.unwrap_or(200)) }

#[tauri::command]
fn new_conversation() { history::new_conversation(); }

#[tauri::command]
fn clear_history() { history::clear(); }

#[tauri::command]
fn overlay_resize(app: AppHandle, w: f64, h: f64) { overlay::resize(&app, w, h); }

#[tauri::command]
fn overlay_dismiss(app: AppHandle) { overlay::set_interactive(&app, false); overlay::set_visible(&app, false); }

#[tauri::command]
fn open_data_dir() { let _ = std::process::Command::new("explorer.exe").arg(config::data_dir()).spawn(); }

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let data = config::data_dir();
    let _ = std::fs::create_dir_all(&data);
    screen::clean_old();
    let _ = log::set_logger(&LOGGER).map(|_| log::set_max_level(log::LevelFilter::Info));
    // Keep the WebView2 cache off C:
    std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", data.join("webview"));
    let core_state = Arc::new(Core::new());

    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, sc, ev| on_shortcut(app, sc, ev.state()))
                .build(),
        )
        .manage(core_state.clone())
        .invoke_handler(tauri::generate_handler![get_settings, save_settings, app_info, list_mics, get_memory, save_memory,
            read_log, test_microphone, test_claude, open_data_dir, get_history, clear_history, new_conversation, overlay_resize, overlay_dismiss])
        .setup(move |app| {
            let h = app.handle().clone();
            let s = core_state.settings.read().unwrap().clone();
            if let Err(e) = register_shortcuts(&h) { log::error!("{e}"); if let Some(w) = app.get_webview_window("settings") { let _ = w.show(); } }
            overlay::create(&h)?;
            overlay::spawn_follow(&h);
            // First run: show the settings window (it hosts the onboarding flow).
            if !s.onboarded { if let Some(w) = app.get_webview_window("settings") { let _ = w.show(); } }
            let open = MenuItemBuilder::with_id("open", "Open Settings").build(app)?;
            let toggle = MenuItemBuilder::with_id("toggle", "Enable / Disable Hey Computer").build(app)?;
            let cancel_i = MenuItemBuilder::with_id("cancel", "Cancel Current Task").build(app)?;
            let mic = MenuItemBuilder::with_id("mic", "Test Microphone").build(app)?;
            let about = MenuItemBuilder::with_id("about", "About Hey Computer").build(app)?;
            let quit = MenuItemBuilder::with_id("quit", "Exit Hey Computer").build(app)?;
            let menu = MenuBuilder::new(app).items(&[&open, &toggle, &cancel_i, &mic, &about, &quit]).build()?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Hey Computer")
                .menu(&menu)
                .on_menu_event(|app, ev| match ev.id().as_ref() {
                    "open" => { if let Some(w) = app.get_webview_window("settings") { let _ = w.show(); let _ = w.set_focus(); } }
                    "toggle" => { let c = core(app); let v = !c.enabled.load(Ordering::SeqCst); c.enabled.store(v, Ordering::SeqCst); emit(app, "Idle", if v { "Enabled" } else { "Disabled" }, "info"); }
                    "cancel" => cancel(app),
                    "mic" | "about" => {
                        if let Some(w) = app.get_webview_window("settings") { let _ = w.show(); let _ = w.set_focus(); }
                        let _ = app.emit("riri-goto", ev.id().as_ref());
                    }
                    "quit" => { cancel(app); app.exit(0); }
                    _ => {}
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(|w, ev| {
            // closing settings hides it; Riri keeps running in the tray
            if let tauri::WindowEvent::CloseRequested { api, .. } = ev { api.prevent_close(); let _ = w.hide(); }
        })
        .run(tauri::generate_context!())
        .expect("error while running Riri");
}

#[cfg(test)]
mod tests {
    use super::parse_yes_no;
    #[test]
    fn yes_no() {
        assert_eq!(parse_yes_no("Yes, please."), Some(true));
        assert_eq!(parse_yes_no("Yeah go ahead"), Some(true));
        assert_eq!(parse_yes_no("No."), Some(false));
        assert_eq!(parse_yes_no("No, don't do it"), Some(false));
        assert_eq!(parse_yes_no("Never mind"), Some(false));
        assert_eq!(parse_yes_no("Create the folder and open it."), Some(true));
        assert_eq!(parse_yes_no("banana"), None);
    }
}
