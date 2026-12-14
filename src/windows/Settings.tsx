// Copyright © 2026 Mayank Singh. All rights reserved.
import { useEffect, useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Cfg = {
  enabled: boolean; mode: string; shortcut: string; agent_shortcut: string; cancel_key: string;
  microphone: string | null; model_dir: string; claude_path: string | null; agent_timeout_secs: number;
  web_access: boolean; accent: string; success_ms: number; debug: boolean; inference: string;
  vocabulary: [string, string][]; autostart: boolean; history: boolean; pc_control: boolean; screen_awareness: boolean; onboarded: boolean;
};
type Entry = { conv: number; ts: number; kind: string; heard: string; result: string; ok: boolean };
type Info = { shortcut_error: string; model_ready: boolean; claude_found: boolean; data_dir: string; enabled: boolean; version: string };

const TABS = ["General", "History", "Audio", "Claude", "Memory", "Vocabulary", "Appearance", "Diagnostics", "About"] as const;

function Row({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-6 py-3 border-b border-white/5">
      <div><div className="text-sm font-medium">{label}</div>{hint && <div className="text-xs text-white/50 mt-0.5 max-w-sm">{hint}</div>}</div>
      <div className="shrink-0">{children}</div>
    </div>
  );
}
const inputCls = "bg-white/5 border border-white/10 rounded-lg px-3 py-1.5 text-sm outline-none focus:border-[var(--accent)] w-64";
const btnCls = "rounded-lg px-3 py-1.5 text-sm font-medium bg-[var(--accent)] text-white hover:brightness-110 disabled:opacity-40";
const ghostCls = "rounded-lg px-3 py-1.5 text-sm border border-white/15 hover:bg-white/5";

function Toggle({ on, set }: { on: boolean; set: (v: boolean) => void }) {
  return (
    <button onClick={() => set(!on)} aria-pressed={on} className={`w-11 h-6 rounded-full transition ${on ? "bg-[var(--accent)]" : "bg-white/15"} relative`}>
      <span className={`absolute top-0.5 w-5 h-5 rounded-full bg-white transition-all ${on ? "left-[22px]" : "left-0.5"}`} />
    </button>
  );
}

/** Click, then press the combination you want. Escape alone cancels capture. */
function ShortcutInput({ value, set }: { value: string; set: (v: string) => void }) {
  const [cap, setCap] = useState(false);
  const onKey = (e: React.KeyboardEvent) => {
    if (!cap) return;
    e.preventDefault();
    if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return;
    if (e.key === "Escape" && !e.ctrlKey && !e.altKey && !e.shiftKey) { setCap(false); return; }
    const parts: string[] = [];
    if (e.ctrlKey) parts.push("Ctrl"); if (e.altKey) parts.push("Alt"); if (e.shiftKey) parts.push("Shift"); if (e.metaKey) parts.push("Super");
    const k = e.code.startsWith("Key") ? e.code.slice(3) : e.code.startsWith("Digit") ? e.code.slice(5) : e.code;
    parts.push(k);
    set(parts.join("+")); setCap(false);
  };
  return <button onKeyDown={onKey} onClick={() => setCap(true)} onBlur={() => setCap(false)} className={`${inputCls} text-left`}>{cap ? "Press the keys..." : value || "Not set"}</button>;
}

export default function Settings() {
  const [cfg, setCfg] = useState<Cfg | null>(null);
  const [info, setInfo] = useState<Info | null>(null);
  const [tab, setTab] = useState<(typeof TABS)[number]>("General");
  const [mics, setMics] = useState<string[]>([]);
  const [msg, setMsg] = useState("");
  const [busy, setBusy] = useState("");
  const [mem, setMem] = useState<[string, string]>(["", ""]);
  const [log, setLog] = useState("");
  const [step, setStep] = useState(0);
  const [hist, setHist] = useState<Entry[]>([]);
  const loadHist = async () => setHist(await invoke<Entry[]>("get_history", { limit: 200 }));

  const refresh = async () => {
    setCfg(await invoke<Cfg>("get_settings"));
    setInfo(await invoke<Info>("app_info"));
    setMics(await invoke<string[]>("list_mics"));
    setMem(await invoke<[string, string]>("get_memory"));
  };
  useEffect(() => {
    refresh();
    const u = listen<string>("riri-goto", (e) => setTab(e.payload === "about" ? "About" : "Audio"));
    return () => { u.then((f) => f()); };
  }, []);
  useEffect(() => { if (tab === "History") loadHist(); }, [tab]);
  useEffect(() => { if (cfg) document.documentElement.style.setProperty("--accent", cfg.accent); }, [cfg?.accent]);

  if (!cfg || !info) return <div className="p-8 text-white/60">Loading...</div>;
  const upd = (p: Partial<Cfg>) => setCfg({ ...cfg, ...p });
  const save = async (next: Cfg = cfg) => {
    try { await invoke("save_settings", { settings: next }); setMsg("Saved"); setInfo(await invoke<Info>("app_info")); }
    catch (e) { setMsg(String(e)); }
    setTimeout(() => setMsg(""), 4000);
  };
  const run = async (name: string, fn: () => Promise<string>) => {
    setBusy(name); setMsg("");
    try { setMsg(await fn()); } catch (e) { setMsg(String(e)); }
    setBusy("");
  };
  const testMic = () => run("mic", async () => {
    const peak = await invoke<number>("test_microphone");
    return peak > 0.05 ? `Microphone works (peak ${(peak * 100).toFixed(0)}%)` : "Very quiet: speak while testing, or pick another microphone";
  });
  const testClaude = () => run("claude", async () => { await invoke<string>("test_claude"); return "Claude is connected"; });

  // ---------- onboarding ----------
  if (!cfg.onboarded) {
    const steps = [
      { title: "Welcome to Hey Computer", body: <p className="text-white/70">When you speak, Hey Computer writes. When you say “Hey Computer”, it acts. Hold <b>{cfg.shortcut}</b> and talk to dictate into any app. Start with “Hey Computer” and Hey Computer will help you with that request.</p> },
      { title: "Microphone", body: <div className="space-y-3"><p className="text-white/70">Hey Computer needs a microphone. Windows may ask for permission the first time.</p>
        <select className={inputCls} value={cfg.microphone ?? ""} onChange={(e) => upd({ microphone: e.target.value || null })}><option value="">System default</option>{mics.map((m) => <option key={m}>{m}</option>)}</select>
        <div><button className={btnCls} disabled={busy === "mic"} onClick={testMic}>{busy === "mic" ? "Listening... speak now" : "Test microphone"}</button></div></div> },
      { title: "Speech model", body: <p className="text-white/70">{info.model_ready ? "The Parakeet speech model is installed. Speech stays on this computer." : <>The speech model was not found in <code>{cfg.model_dir}</code>. Dictation will not work until it is installed.</>}</p> },
      { title: "Claude Code", body: <div className="space-y-3"><p className="text-white/70">{info.claude_found ? "Claude Code was found." : "Claude Code was not found. Install it to use “Hey Computer” commands."} If you have not signed in, run <code>claude</code> in a terminal once.</p>
        <button className={btnCls} disabled={busy === "claude"} onClick={testClaude}>{busy === "claude" ? "Testing..." : "Test connection"}</button></div> },
      { title: "You're set", body: <p className="text-white/70">Hey Computer lives in the system tray. Hold <b>{cfg.shortcut}</b> to dictate, press <b>{cfg.cancel_key}</b> to cancel. Change anything later in Settings.</p> },
    ];
    const s = steps[step];
    return (
      <div className="h-full flex items-center justify-center p-8">
        <div className="w-[520px] rounded-2xl bg-white/[.04] border border-white/10 p-8 space-y-5">
          <div className="text-xs text-white/40">Step {step + 1} of {steps.length}</div>
          <h1 className="text-2xl font-semibold">{s.title}</h1>
          {s.body}
          {msg && <div className="text-sm text-[var(--accent)]">{msg}</div>}
          <div className="flex justify-between pt-2">
            <button className={ghostCls} disabled={step === 0} onClick={() => { setStep(step - 1); setMsg(""); }}>Back</button>
            {step < steps.length - 1
              ? <button className={btnCls} onClick={() => { setStep(step + 1); setMsg(""); }}>Next</button>
              : <button className={btnCls} onClick={async () => { const n = { ...cfg, onboarded: true }; setCfg(n); await save(n); }}>Finish</button>}
          </div>
        </div>
      </div>
    );
  }

  const panes: Record<(typeof TABS)[number], ReactNode> = {
    General: (<>
      <Row label="Hey Computer enabled"><Toggle on={cfg.enabled} set={(v) => upd({ enabled: v })} /></Row>
      <Row label="Talk mode" hint="Push-to-talk: hold the shortcut while speaking. Toggle: press once to start, again to stop.">
        <select className={inputCls} value={cfg.mode} onChange={(e) => upd({ mode: e.target.value })}><option value="push">Push to talk</option><option value="toggle">Toggle</option></select></Row>
      <Row label="Dictation shortcut" hint="Fn+Alt can't be detected by Windows apps, so the default is Ctrl+Alt+Space."><ShortcutInput value={cfg.shortcut} set={(v) => upd({ shortcut: v })} /></Row>
      <Row label="Ask-Claude shortcut" hint="Everything you say goes to Claude, without needing “Hey Computer”."><ShortcutInput value={cfg.agent_shortcut} set={(v) => upd({ agent_shortcut: v })} /></Row>
      <Row label="Cancel key"><input className={inputCls} value={cfg.cancel_key} onChange={(e) => upd({ cancel_key: e.target.value })} /></Row>
      <Row label="Keep history" hint="Saves what you say and what happened, on this PC only."><Toggle on={cfg.history} set={(v) => upd({ history: v })} /></Row>
      <Row label="Start with Windows"><Toggle on={cfg.autostart} set={(v) => upd({ autostart: v })} /></Row>
    </>),
    History: (<div className="pt-3 space-y-3">
      <div className="flex gap-2"><button className={ghostCls} onClick={loadHist}>Refresh</button>
        <button className={ghostCls} onClick={async () => { await invoke("new_conversation"); setMsg("New conversation started"); loadHist(); }}>New conversation</button>
        <button className={ghostCls} onClick={async () => { await invoke("clear_history"); setHist([]); }}>Clear history</button></div>
      <p className="text-xs text-white/50">Hey Computer works like a chat: it remembers the current conversation (what you asked and what it did), so you can say “what did you send Abhishek?”. A new conversation starts after a few hours of quiet, when you press the button, or when you say “start a new conversation”.</p>
      {hist.length === 0 && <p className="text-sm text-white/50">Nothing yet. Dictate something or ask Claude and it will show up here.</p>}
      {hist.map((h, i) => (<div key={i}>
        {(i === 0 || hist[i - 1].conv !== h.conv) && <div className="text-xs uppercase tracking-wide text-[var(--accent)] pt-3 pb-1">{h.conv ? `Conversation · ${new Date(h.conv * 1000).toLocaleString()}` : "Earlier"}</div>}
        <div className="rounded-xl border border-white/10 bg-white/[.03] p-3 space-y-1.5">
          <div className="flex items-center justify-between text-xs text-white/50">
            <span>{new Date(h.ts * 1000).toLocaleString()} · <b className={h.ok ? "text-green-400" : "text-red-400"}>{h.kind === "ask" ? "Asked Claude" : "Dictation"}{h.ok ? "" : " (failed)"}</b></span>
            <button className="hover:text-white" onClick={() => navigator.clipboard.writeText(h.result)}>Copy result</button></div>
          <div className="text-xs text-white/50">You said:</div>
          <div className="text-sm whitespace-pre-wrap">{h.heard}</div>
          {h.kind === "ask" && <><div className="text-xs text-white/50 pt-1">Result:</div><div className="text-sm whitespace-pre-wrap text-white/90">{h.result}</div></>}
        </div></div>))}</div>),
    Audio: (<>
      <Row label="Microphone"><select className={inputCls} value={cfg.microphone ?? ""} onChange={(e) => upd({ microphone: e.target.value || null })}><option value="">System default</option>{mics.map((m) => <option key={m}>{m}</option>)}</select></Row>
      <Row label="Test microphone" hint="Records 2 seconds and checks the level."><button className={btnCls} disabled={busy === "mic"} onClick={testMic}>{busy === "mic" ? "Listening..." : "Test"}</button></Row>
      <Row label="Speech model folder"><input className={inputCls} value={cfg.model_dir} onChange={(e) => upd({ model_dir: e.target.value })} /></Row>
      <Row label="Model status"><span className={info.model_ready ? "text-green-400" : "text-red-400"}>{info.model_ready ? "Installed" : "Missing"}</span></Row>
      <Row label="Processing" hint="CPU is used today. GPU and NPU options are planned."><select className={inputCls} value={cfg.inference} onChange={(e) => upd({ inference: e.target.value })}><option value="auto">Automatic</option><option value="cpu">CPU</option><option value="gpu" disabled>GPU (coming soon)</option></select></Row>
    </>),
    Claude: (<>
      <Row label="Claude Code path" hint="Leave empty to auto-detect."><input className={inputCls} placeholder="auto" value={cfg.claude_path ?? ""} onChange={(e) => upd({ claude_path: e.target.value || null })} /></Row>
      <Row label="Let Claude do tasks on this PC" hint="Claude runs the work itself: creates files and projects, runs commands, opens apps and websites, copies to the clipboard. It works in the workspace folder, never deletes or overwrites your files, and asks by voice before anything risky. Turn off for answers only."><Toggle on={cfg.pc_control} set={(v) => upd({ pc_control: v })} /></Row>
      <Row label="Web research" hint="Lets Claude search the web for “Hey Computer” requests."><Toggle on={cfg.web_access} set={(v) => upd({ web_access: v })} /></Row>
      <Row label="Screen awareness" hint="Lets Claude look at your screen when a request needs it (for example “what am I looking at?”). A screenshot of the monitor you're working on is sent to Claude, only on request, and deleted right after. Nothing is captured in the background."><Toggle on={cfg.screen_awareness} set={(v) => upd({ screen_awareness: v })} /></Row>
      <Row label="Timeout (seconds)"><input type="number" className={inputCls} min={20} max={900} value={cfg.agent_timeout_secs} onChange={(e) => upd({ agent_timeout_secs: Number(e.target.value) })} /></Row>
      <Row label="Connection" hint={info.claude_found ? "Uses one small request." : "Claude Code was not found."}><button className={btnCls} disabled={busy === "claude"} onClick={testClaude}>{busy === "claude" ? "Testing..." : "Test connection"}</button></Row>
    </>),
    Memory: (<div className="space-y-5 pt-3">
      {(["identity.md", "user.md"] as const).map((f, i) => (
        <div key={f}><div className="flex justify-between mb-1"><div className="text-sm font-medium">{f === "identity.md" ? "Assistant identity" : "What Riri knows about you"}</div>
          <button className={ghostCls} onClick={async () => { try { await invoke("save_memory", { name: f, content: mem[i] }); setMsg(`${f} saved`); } catch (e) { setMsg(String(e)); } }}>Save {f}</button></div>
          <textarea className="w-full h-40 bg-white/5 border border-white/10 rounded-lg p-3 text-sm font-mono outline-none focus:border-[var(--accent)]" value={mem[i]} onChange={(e) => setMem(i === 0 ? [e.target.value, mem[1]] : [mem[0], e.target.value])} /></div>))}
      <p className="text-xs text-white/50">Say “Hey Computer, remember that ...” and it adds a line to user.md.</p></div>),
    Vocabulary: (<div className="pt-3 space-y-2">
      <p className="text-xs text-white/50">Fix words the speech model gets wrong: heard text → replacement.</p>
      {cfg.vocabulary.map(([a, b], i) => (
        <div key={i} className="flex gap-2">
          <input className={inputCls} value={a} onChange={(e) => upd({ vocabulary: cfg.vocabulary.map((v, j) => (j === i ? [e.target.value, v[1]] : v)) })} />
          <input className={inputCls} value={b} onChange={(e) => upd({ vocabulary: cfg.vocabulary.map((v, j) => (j === i ? [v[0], e.target.value] : v)) })} />
          <button className={ghostCls} onClick={() => upd({ vocabulary: cfg.vocabulary.filter((_, j) => j !== i) })}>Remove</button></div>))}
      <button className={ghostCls} onClick={() => upd({ vocabulary: [...cfg.vocabulary, ["", ""]] })}>Add word</button></div>),
    Appearance: (<>
      <Row label="Accent colour"><input type="color" value={cfg.accent} onChange={(e) => upd({ accent: e.target.value })} className="w-12 h-8 bg-transparent" /></Row>
      <Row label="Show “Done” for (ms)"><input type="number" className={inputCls} min={500} max={6000} step={100} value={cfg.success_ms} onChange={(e) => upd({ success_ms: Number(e.target.value) })} /></Row>
    </>),
    Diagnostics: (<div className="pt-3 space-y-3">
      <div className="flex gap-2"><button className={ghostCls} onClick={async () => setLog(await invoke<string>("read_log"))}>Show log</button>
        <button className={ghostCls} onClick={() => invoke("open_data_dir")}>Open data folder</button></div>
      <pre className="h-72 overflow-auto bg-black/30 rounded-lg p-3 text-xs whitespace-pre-wrap">{log || "Press “Show log”."}</pre></div>),
    About: (<div className="pt-4 space-y-2 text-sm text-white/70"><div className="text-xl font-semibold text-white">Hey Computer {info.version}</div>
      <p>When you speak, Hey Computer writes. When you say “Hey Computer”, it acts.</p><p>Data folder: <code>{info.data_dir}</code></p><p>Copyright © 2026 Mayank Singh. All rights reserved.</p></div>),
  };

  return (
    <div className="h-full flex">
      <nav className="w-48 border-r border-white/10 p-3 space-y-1 shrink-0">
        <div className="px-3 py-2 text-lg font-semibold" style={{ color: cfg.accent }}>Hey Computer</div>
        {TABS.map((t) => <button key={t} onClick={() => { setTab(t); setMsg(""); }} className={`w-full text-left px-3 py-2 rounded-lg text-sm ${tab === t ? "bg-white/10 font-medium" : "hover:bg-white/5 text-white/70"}`}>{t}</button>)}
      </nav>
      <main className="flex-1 p-6 overflow-auto">
        {info.shortcut_error && <div className="mb-3 rounded-lg border border-amber-400/40 bg-amber-400/10 p-3 text-sm text-amber-200">Shortcut problem: {info.shortcut_error}. Another app (for example a dictation tool) may be using it. Pick a different one in General and save.</div>}
        <h2 className="text-xl font-semibold mb-2">{tab}</h2>
        {panes[tab]}
        <div className="sticky bottom-0 mt-6 pt-3 flex items-center gap-3 bg-[#14121c]">
          <button className={btnCls} onClick={() => save()}>Save settings</button>
          <span className="text-sm text-[var(--accent)]">{msg}</span>
        </div>
      </main>
    </div>
  );
}
