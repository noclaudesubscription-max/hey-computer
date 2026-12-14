# Hey Computer — handoff / full project context

Copyright © 2026 Mayank Singh. All rights reserved. (Internal code name "Riri": crate `riri`, bundle id `app.riri.desktop`, env var `RIRI_DATA_DIR`, files like `riri.log`. User-facing name is **Hey Computer**.)

> Complete feature list and project history: see PROJECT_CONTEXT.md.

## What it is
A desktop voice agent. Two behaviours:
1. **Dictation** — hold the talk key (default `Alt+Space`), speak, release: offline speech-to-text, text is pasted into the focused field (previous clipboard restored).
2. **Agent** — a request starting with the wake phrase ("Hey Computer, …"; the speech model often drops "Hey", so a leading "Computer," or "Computer <command>" also counts) or pressed with the agent key (`Ctrl+Alt+R`, skips the wake word) goes to the **Claude Code CLI** (`claude -p`). Claude does the work itself with its own tools (files, shell, web); Hey Computer is only the go-between: mic → text, typing results into the focused app, spoken yes/no approvals, screenshots, overlay UI.

Product principles the owner cares about (do not regress):
- Hey Computer must be a thin medium to Claude, never a blocker: do NOT re-implement PC actions in Rust; improve the prompt/tools instead.
- Ask permission as rarely as possible; only for destructive/very complicated things, and by **voice** (hold talk key, say yes/no), not dialogs.
- Overlay is a small bubble that follows the cursor; live transcript while speaking; result text fades on a single click.
- It behaves like one continuous chat (conversation memory), not a new session per task.
- Fresh context: the active window/folder is read at the moment of each request; screenshots are taken fresh and deleted after the request.

## Architecture (src-tauri/src)
| file | role |
|---|---|
| `lib.rs` | Core state machine (`Phase`: Idle/Recording/Transcribing/Agent/Approval/Inserting), shortcuts, tray, Tauri commands, `run_agent` loop (screenshots, voice approval, progress), live-partial transcription thread |
| `agent.rs` | Claude CLI bridge: system prompt, tool list, deny-list, `--json-schema` reply protocol, stream-json progress parsing. Replaceable by an official commercial integration |
| `asr.rs` | sherpa-onnx offline recogniser, Parakeet Unified en 0.6B int8 (`nemo_transducer`), CPU |
| `audio.rs` | cpal capture, resample to 16 kHz, speech detection, `snapshot()` for live partials |
| `wake.rs` | deterministic wake-phrase routing (no LLM) |
| `insert.rs` | clipboard paste, selection capture, copy-to-clipboard |
| `screen.rs` | screenshot of the monitor with the target window (GDI), downscale, PNG; `looks_visual()` pre-capture heuristic |
| `activewin.rs` | active window app/title + File Explorer folder path, sent with every request |
| `overlay.rs` | transparent, click-through, non-activating, always-on-top cursor-following window |
| `history.rs` | `history.jsonl` log + conversation grouping; `context()` feeds the last turns to Claude |
| `memory.rs`, `config.rs` | `identity.md`/`user.md` memory files; settings + data dir |
Frontend: `src/windows/Overlay.tsx` (bubble, waveform, live text), `src/windows/Settings.tsx` (onboarding + tabs), hash routing in `main.tsx` (`#/overlay`).

### Claude bridge details (agent.rs)
- Spawns `claude -p --output-format stream-json --verbose --no-session-persistence --json-schema <SCHEMA> --system-prompt … --permission-mode dontAsk --tools … --allowedTools … --disallowedTools <DENY>`; prompt via stdin; `--strict-mcp-config --disable-slash-commands --setting-sources project` keep runs lean (user plugins/hooks otherwise add seconds and cost).
- Child env is scrubbed of `CLAUDE*` (except `CLAUDE_CONFIG_DIR`) and `ANTHROPIC_BASE_URL` so a Hey Computer started from inside another Claude session doesn't inherit that session's auth.
- Reply types: `insert_text`, `replace_text`, `copy_text` (only when PC control is off), `action_completed`, `memory_update`, `clarification`, `approval_required` (→ voice yes/no → re-run with approval note), `need_screenshot` (→ capture → re-run, max 4), `error`.
- `pc_control` setting (default on) gives Claude Bash/Write/Edit/Read/Glob/Grep; off = answers only. Workspace for new projects: `<data>/workspace`. Prompt contains Windows-specific how-tos (open apps, Chrome, clipboard) — **these must be rewritten for macOS**.
- Verified working with Claude Code CLI 2.1.x. Timeout default 600 s.

### Data directory
`config::data_dir()` = env `RIRI_DATA_DIR`, else the hard-coded Windows path `D:\Claude Code\RIri Data` (**change the default per platform**, e.g. `~/Library/Application Support/HeyComputer` on macOS). Contents: `settings.json`, `identity.md`, `user.md`, `history.jsonl`, `conversation.json`, `logs/riri.log`, `workspace/`, `screens/`, `models/parakeet-unified-int8/` (`encoder.int8.onnx`, `decoder.int8.onnx`, `joiner.int8.onnx`, `tokens.txt` — **not in git**; download the sherpa-onnx Parakeet Unified en 0.6B int8 model and place it there; verify its license first).

## State
Working on Windows 11 (tested by the owner): dictation, wake routing, Claude tasks, screen awareness, voice approvals, live transcript, history/conversation memory, click-to-fade overlay, settings/onboarding, NSIS installer.
Known open items: real-audio dictation accuracy/`feature_dim` unverified; password-field detection not built; GPU/NPU backends not built; docs deferred (LICENSE decision, THIRD_PARTY_NOTICES.md, DEPENDENCIES.md incl. `png`, sherpa-onnx, NVIDIA model license, IP_OWNERSHIP.md, ARCHITECTURE.md); whether distributing a Claude-Code-driven app commercially is permitted is unresolved (don't assume a personal subscription allows it).

## Setting up on a Mac (the owner's next step) — this is a PORT, not just a build
The code is **Windows-only today**. Expect to do these, in order:
1. Install: Xcode CLT, Rust (`rustup`), Node 20+, Claude Code CLI (`claude`, then sign in). `rust-toolchain.toml` pins `stable-x86_64-pc-windows-msvc` → change/remove it for macOS (aarch64-apple-darwin).
2. `Cargo.toml`: the `windows` crate is unconditional → move it under `[target.'cfg(windows)'.dependencies]` and gate every use.
3. Port these Windows-specific modules behind `#[cfg(target_os)]`:
   - `screen.rs` (GDI BitBlt) → macOS screen capture (e.g. `screencapture -x` or CoreGraphics; needs Screen Recording permission).
   - `activewin.rs` (Win32 + Explorer COM via PowerShell) → frontmost app/window title via AppleScript/`osascript` or NSWorkspace; Finder folder via AppleScript.
   - `overlay.rs` window styles (`WS_EX_NOACTIVATE|TOOLWINDOW|TRANSPARENT`, `GetAsyncKeyState`, foreground window) → NSPanel-style non-activating, click-through window; Tauri `set_ignore_cursor_events` helps.
   - `insert.rs` paste uses enigo Ctrl+V → Cmd+V; needs Accessibility permission.
   - `lib.rs` `#[cfg(windows)]` blocks, `agent.rs` `CREATE_NO_WINDOW`, `find_claude()` (looks for `%USERPROFILE%\.local\bin\claude.exe` → use `claude` on PATH / `~/.local/bin/claude`).
   - Default shortcut `Alt+Space` conflicts with macOS (Spotlight/Alfred, and Option+Space types a character) → pick e.g. `Ctrl+Option+Space` or `Cmd+Shift+Space`.
   - Prompt how-tos in `agent.rs` (`FULL_RULES`): replace `cmd start`, PowerShell `Get-StartApps`, `Set-Clipboard` with `open -a`, `open`, `pbcopy`, and zsh/bash paths. Drop the "never write to C:" rule.
   - `tauri.conf.json`: bundle targets `["nsis"]` → add `dmg`/`app`; add macOS entitlements/Info.plist usage strings (Microphone, Screen Recording, Accessibility, Automation). Tray, global-shortcut, cpal, arboard, enigo, sherpa-onnx all support macOS.
4. Download the Parakeet model into the data dir (see above); sherpa-onnx crate downloads/links its runtime at build time.
5. `npm install && npm run tauri dev` to iterate; `npm run tauri build` for a bundle.
6. Re-test with real audio. Keep behaviour identical to the principles above.

## Windows build notes (original machine only)
Memory/disk constrained: portable MSVC on D:, `scripts/env.cmd` + `scripts/package.cmd` (single cargo job, LTO off for the installer). On a normal machine just use `npm run tauri build`. Tests: `cargo test --lib` in `src-tauri` (12 tests; they share `RIRI_DATA_DIR` through `config::ENV_LOCK`).

## Rules for working on this repo
See CLAUDE.md: original proprietary product (never copy Handy/HeyClicky code), permissive-license dependencies only (record each in DEPENDENCIES.md/THIRD_PARTY_NOTICES.md), copyright header on original files, don't add an open-source license, keep Claude test calls minimal (they use the owner's subscription), ask the owner before destructive actions. Machine-specific rules in CLAUDE.md about drive D:/C: apply to the owner's Windows PC only, not the Mac.
