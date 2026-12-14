// Copyright © 2026 Mayank Singh. All rights reserved.
import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";

type Status = { phase: string; message: string; level: string };
const BARS = 7;

export default function Overlay() {
  const [st, setSt] = useState<Status>({ phase: "Idle", message: "", level: "info" });
  const [partial, setPartial] = useState("");
  const [bars, setBars] = useState<number[]>(Array(BARS).fill(0.08));
  const level = useRef(0);
  const box = useRef<HTMLDivElement>(null);
  const [leaving, setLeaving] = useState(false);

  useEffect(() => {
    const subs = [
      listen<Status>("riri-status", (e) => { setSt(e.payload); if (e.payload.phase !== "Idle") setLeaving(false); if (e.payload.phase !== "Recording") setPartial(""); }),
      listen<string>("riri-partial", (e) => setPartial(e.payload)),
      listen<number>("riri-level", (e) => { level.current = Math.min(1, e.payload * 6); }),
    ];
    let raf = 0;
    const tick = (t: number) => {
      setBars(Array.from({ length: BARS }, (_, i) => {
        const wave = 0.5 + 0.5 * Math.sin(t / 140 + i * 0.7);
        return 0.1 + level.current * (0.35 + 0.65 * wave);
      }));
      level.current *= 0.9;
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => { subs.forEach((s) => s.then((u) => u())); cancelAnimationFrame(raf); };
  }, []);

  // Keep the window exactly as big as the bubble, so nothing invisible sits over other apps.
  useEffect(() => {
    if (!box.current) return;
    const el = box.current;
    const send = () => { const r = el.getBoundingClientRect(); invoke("overlay_resize", { w: Math.ceil(r.width) + 14, h: Math.ceil(r.height) + 14 }); };
    send();
    const ro = new ResizeObserver(send);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // One click on a finished result fades it away slowly, then hides it.
  const done = st.phase === "Completed" || st.phase === "Failed";
  const dismiss = () => { if (!done || leaving) return; setLeaving(true); setTimeout(() => invoke("overlay_dismiss"), 800); };
  const fadeOut = leaving || st.phase === "Idle";

  const color = st.level === "error" ? "#ff6b6b" : st.level === "warn" ? "#ffb454" : st.level === "success" ? "#4ade80" : "#a99bff";
  const busy = ["Transcribing", "Agent", "Inserting"].includes(st.phase);
  const rec = st.phase === "Recording";

  return (
    <div ref={box} style={{ padding: 6, display: "inline-block", opacity: fadeOut ? 0 : 1, transition: `opacity ${leaving ? 0.8 : 0.4}s ease`, cursor: done ? "pointer" : "default" }} onClick={dismiss}>
      <div style={{ display: "inline-flex", alignItems: "flex-start", gap: 10, padding: rec ? "7px 11px" : "10px 14px", borderRadius: 12,
        background: "rgba(24,20,38,.95)", border: `1px solid ${color}55`, boxShadow: "0 6px 24px rgba(0,0,0,.45)", maxWidth: rec ? 300 : 370 }}>
        {rec ? (
          <div style={{ display: "flex", alignItems: "center", gap: 2, height: 18, marginTop: 1 }}>
            {bars.map((b, i) => <div key={i} style={{ width: 3, height: `${Math.round(b * 18)}px`, minHeight: 3, borderRadius: 2, background: color }} />)}
          </div>
        ) : busy ? (
          <div className="riri-spin" style={{ width: 16, height: 16, borderRadius: "50%", border: `2px solid ${color}44`, borderTopColor: color }} />
        ) : (
          <div style={{ width: 10, height: 10, borderRadius: "50%", background: color }} />
        )}
        <span className={busy ? "riri-pulse" : ""} style={{ fontSize: 13, fontWeight: rec ? 500 : 600, lineHeight: 1.45, color: "#f4f1ff", whiteSpace: "pre-wrap", overflowWrap: "anywhere", maxHeight: 230, overflow: "hidden" }}>
          {rec ? (partial ? (partial.length > 90 ? "…" + partial.slice(-90) : partial) : "Listening...") : (st.message || st.phase)}
        </span>
      </div>
    </div>
  );
}
