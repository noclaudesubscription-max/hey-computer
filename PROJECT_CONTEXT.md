# Hey Computer — complete feature list and project history

Copyright © 2026 Mayank Singh. All rights reserved.
Read together with HANDOFF.md (architecture + macOS porting plan) and CLAUDE.md (rules).
Tagline: **"When you speak, it writes. When you say 'Hey Computer', it acts."**

## 1. Everything the tool can do today (Windows 11)

### Voice input
- **Global push-to-talk** (default `Alt+Space`, configurable). Hold to talk; release to finish. A "toggle" mode also exists. `Esc`-style cancel key is configurable. If the shortcut is taken by another app, Settings shows a conflict banner.
- **Offline speech-to-text**: NVIDIA Parakeet Unified en 0.6B (int8) via sherpa-onnx, CPU only, nothing leaves the machine for transcription. Microphone selectable; custom **vocabulary / replacements** list; speech detection skips silence.
- **Live transcript**: while you speak, a small bubble by the cursor types out the words as they are recognised (re-transcribes the audio so far about every 0.6 s), with a tiny waveform. Falls back to "Listening…".

### Dictation (default behaviour)
- Transcript is **pasted into whatever field has focus** (previous clipboard restored). If focus moved, the text is copied to the clipboard instead and you are told.

### Agent mode ("Hey Computer, …")
- **Wake routing is deterministic (no LLM)**: "Hey Computer, …", a bare leading "Computer, …"/"Computer <command>" (the speech model often drops "Hey"), with fuzzy matching of mis-hearings. "Computer science" stays dictation. `Ctrl+Alt+R` = ask Claude directly, no wake word.
- The request goes to the **Claude Code CLI** (`claude -p`). **Claude does the task itself** with its own tools: creates files/projects, runs shell commands, opens apps/folders/websites (e.g. "create a login page and open it in Chrome"), copies to the clipboard, researches the web (WebSearch/WebFetch), reads files. Hey Computer is only the middleman; it deliberately does *not* re-implement PC actions.
- **Text results**: Claude can return text for Hey Computer to type into the focused field (write an email), replace the selected text (rewrite/translate/shorten/proofread — it captures the selection only when your request refers to existing text), or answer in the overlay.
- **Progress shown live**: "Thinking…", "Running a command…", "Writing a file…", "Searching the web…".
- **Safety & permissions**: no dialogs. Claude runs with `dontAsk` + an allow-list of tools and a deny-list of destructive commands (rm -rf, rmdir, del /s, format, diskpart, shutdown, reg delete, git push, Remove-Item…). It never deletes/overwrites your files, installs software or sends things for you without asking; for anything destructive or very complicated it replies `approval_required` and **Hey Computer asks by voice** — you hold the talk key and say yes/no (lenient parsing: "yes please go ahead", "no don't"). A "Let Claude do tasks on this PC" setting turns all this off (answers only).
- **Multi-step requests** in one sentence work (Claude just does them in order).
- Timeout 600 s (configurable), cancellable.

### Screen awareness
- Claude can **look at your screen**: "what am I looking at?", "why am I getting this error?", "how do I draw a rectangle in Figma?", "copy the text on my screen".
- Obviously visual requests pre-capture a screenshot; otherwise Claude can reply `need_screenshot` and Hey Computer captures a **fresh** one (up to 4 per request). Captures only the monitor holding your active window (GDI), downscaled to ≤1800 px, saved as PNG in `<data>\screens`, read by Claude with its Read tool, and **deleted right after the request**. No continuous capture. The overlay hides itself for the shot. Toggle in Settings.
- **Fresh context every request**: the active window (app, title, and the exact folder if it is File Explorer) is read the moment you press the key and sent along, so "this folder"/"here" never resolves to a location from earlier (this was a real bug: files landed in the previous folder).

### Conversation memory ("like a Claude chat")
- Not a new session per task: the last ~14 turns of the current conversation (what you said and what Claude did/answered, with ages) are sent with every request, so "what did you message Abhishek?" or "open the page you created" works.
- A new conversation starts after 3 h idle, from the History tab button, or by saying "start a new conversation / new chat / start over". Older history lives in `history.jsonl` (Claude is told where, and can search it).
- **History tab**: everything you said/dictated and every result, grouped by conversation; optional (setting); clear button.
- **Memory files** `identity.md` (assistant persona) and `user.md` (facts about you; "remember that I…" updates it), editable in Settings.

### Overlay UI
- Small, transparent, always-on-top, click-through bubble that **follows the cursor** (multi-monitor aware), never steals focus; auto-sizes to long answers. States: waveform + live text (recording), spinner (working), result text. Finished results freeze and become clickable: **one click fades it away**; otherwise it auto-hides (time scales with text length, ≤12 s).

### App shell
- Tauri 2 tray app: tray menu (Open Settings, Enable/Disable, Cancel, Test Microphone, About, Exit); Settings window with onboarding and tabs General / History / Audio / Claude / Memory / Vocabulary / Appearance / Diagnostics / About; accent colour; autostart; "Test connection" for Claude; microphone test; log viewer; open data folder; NSIS installer ("Hey Computer_0.1.0_x64-setup.exe").
- Everything local: settings/history/memory/logs in the data dir (see HANDOFF.md).

### Not built yet
Password-field detection (don't dictate into password boxes), GPU/NPU inference backends, real-audio accuracy validation, macOS/Linux ports, the licensing/legal docs, a decision on commercial redistribution of a Claude-Code-driven app.

## 2. How we got here (chronological)
1. **Brief**: Mayank Singh asked for a full Windows voice assistant, originally "Riri": Tauri 2 + React + TypeScript + Tailwind + Rust; offline Parakeet Unified 0.6B speech-to-text through sherpa-onnx (CPU first, hardware-acceleration-ready design); global push-to-talk; dictation by paste; a wake phrase that routes to the Claude Code CLI; cursor-following overlay, tray, settings, onboarding, memory files, installer. Rules: original proprietary product (not a fork of Handy/HeyClicky — a Handy checkout that had been studied was deleted), permissive-license dependencies, everything on drive D: (C: nearly full), no publishing without authorization, ask instead of assuming. Decision: **build the app first, docs later.**
2. **Build environment fights**: low RAM/disk — rustc ran out of virtual memory, a cygwin `link.exe` shadowed MSVC, the default GNU toolchain was replaced by a pinned MSVC toolchain, a portable MSVC on D: was set up with single-job builds. Audio-test deferred ("I'll do it later").
3. **First real use**: shortcut changed to `Alt+Space` (Ctrl+Alt+Space was owned by another app); dictation into text fields fixed; Claude auth failures traced to the app inheriting the session auth of the Claude Code session that launched it (fixed by scrubbing `CLAUDE*`/`ANTHROPIC_BASE_URL` env vars) plus an expired login.
4. **Wake word**: the speech model heard "Hey Riri" as "Very/They really". Changed the wake word to **"Computer"** → "Hey Computer", with the leading-"Computer" rule because the model drops "Hey".
5. **Rename + history**: app renamed to Hey Computer; added the history log; overlay enlarged so long answers (e.g. "who is the president of Israel") weren't cropped.
6. **OS actions & approvals**: asked to open Figma — it failed (`start Figma` can't resolve Store apps; fixed with `Get-StartApps` + `explorer shell:AppsFolder\<AppID>`), and a Windows approval dialog appeared. Owner wanted **voice yes/no instead of dialogs** and "bypass permission". Then: a misheard drive ("drive T") led to prechecks; a long spoken "yes" wasn't understood → lenient parser; then "ask as little permission as possible… support more than two steps".
7. **Screen awareness** (owner-supplied spec): autonomous screenshots when visual context helps, extra captures mid-task, no continuous capture, no regressions. Verified with "what am I looking at".
8. **Overlay polish**: results lingered too long → single click fades them away.
9. **Copy text from screen** failed because there was no copy action (it pasted instead) → added `copy_text`.
10. **Architecture pivot (the key change)**: owner asked why Hey Computer was so dependent on its own code — "it should just be a medium between Claude and myself, not a blocker… 'create a login page and open it in Chrome' should just pass to Claude". The Rust OS-action layer (`os_actions.rs`) was **deleted**; Claude now gets real tools (Bash/Write/Edit/Read/Glob/Grep + web) with a deny-list, workspace folder, and progress streaming (`stream-json`). Lean-run flags cut a test call from ~$0.21 to ~$0.01.
11. **Live transcript**: small typing bubble while speaking instead of just "Listening".
12. **Conversation memory** added (see above).
13. **Context bugs found in real use**: (a) a new File Explorer folder was ignored in favour of the earlier folder → fresh active-window/Explorer-path context + "always take a fresh screenshot for screen-dependent requests"; (b) "open the HTML page you created" hung because Claude recursively searched `C:\Users` for minutes and had only a vague location → prompt rules: always report full absolute paths, look in the conversation first, never search whole drives, keep commands under 30 s.
14. **Published** to GitHub (public, proprietary/all-rights-reserved, no OSS license) so it can be cloned on a MacBook and continued with Claude Code there → HANDOFF.md + this file.

## 3. Lessons worth remembering
- The speech model mishears made-up names ("Riri") — pick common words for wake phrases; assume the first word may be dropped.
- Never let the assistant infer "where the user is" from chat history; always pass live window/folder state.
- Keep the Claude call lean (strict MCP config, no slash commands, project-only settings) — otherwise user plugins/hooks add seconds, cost and noise.
- Give Claude hard rules about slow searches; one recursive search can look like a freeze.
- Tests that touch the data dir must share `config::ENV_LOCK`.
- The owner's preferences: build first, don't over-ask on minor technical decisions, keep test calls to Claude minimal (their subscription), confirm before destructive actions, never publish without being told (this repo was published on their explicit request).
