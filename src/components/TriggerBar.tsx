import { useEffect, useRef, type MutableRefObject } from "react";
import type { TelemetryFrame, TriggerConfig } from "../types/protocol";

interface TriggerBarProps {
  label: string;
  which: "l2" | "r2";
  telemetryRef: MutableRefObject<TelemetryFrame>;
  config: TriggerConfig;
  compact?: boolean;
}

export function TriggerBar({
  label,
  which,
  telemetryRef,
  config,
  compact = false,
}: TriggerBarProps) {
  const rawBarRef = useRef<HTMLDivElement>(null);
  const outBarRef = useRef<HTMLDivElement>(null);
  const rawTextRef = useRef<HTMLSpanElement>(null);
  const outTextRef = useRef<HTMLSpanElement>(null);
  const activeDotRef = useRef<HTMLSpanElement>(null);

  const whichRef = useRef(which);
  whichRef.current = which;

  useEffect(() => {
    let rafId = 0;
    const tick = () => {
      const f = telemetryRef.current;
      const raw = whichRef.current === "l2" ? f.raw_l2 : f.raw_r2;
      const out = whichRef.current === "l2" ? f.l2 : f.r2;
      const rawPct = Math.round((raw / 255) * 100);
      const outPct = Math.round((out / 255) * 100);

      if (rawBarRef.current) rawBarRef.current.style.width = `${(raw / 255) * 100}%`;
      if (outBarRef.current) outBarRef.current.style.width = `${(out / 255) * 100}%`;
      if (rawTextRef.current) rawTextRef.current.textContent = `${rawPct}%`;
      if (outTextRef.current) outTextRef.current.textContent = `${outPct}%`;
      if (activeDotRef.current) {
        activeDotRef.current.style.opacity = out > 0 ? "1" : "0.2";
      }

      rafId = requestAnimationFrame(tick);
    };
    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  }, [telemetryRef]);

  const minLeft = Math.max(0, Math.min(100, config.min_threshold * 100));
  const maxLeft = Math.max(0, Math.min(100, config.max_threshold * 100));

  return (
    <div className={compact ? "space-y-1" : "space-y-1.5"}>
      <div className="flex items-center justify-between text-xs">
        <div className="flex items-center gap-1.5 font-semibold text-slate-800 dark:text-zinc-200">
          <span
            ref={activeDotRef}
            className="h-2 w-2 rounded-full bg-cyan-500 transition-opacity dark:bg-cyan-400"
          />
          {label}
          {config.hair_trigger_digital && (
            <span className="rounded bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-medium text-amber-700 dark:text-amber-300">
              Digital
            </span>
          )}
        </div>
        <div className="flex items-center gap-2 font-mono text-[11px]">
          <span className="text-rose-600 dark:text-rose-400">
            RAW <span ref={rawTextRef}>0%</span>
          </span>
          <span className="text-cyan-700 dark:text-cyan-400">
            OUT <span ref={outTextRef}>0%</span>
          </span>
        </div>
      </div>

      <div className={`relative w-full overflow-hidden rounded-lg bg-slate-200/80 dark:bg-zinc-800/90 ${compact ? "h-2.5" : "h-4"}`}>
        {/* Raw bar (background rose) */}
        <div
          ref={rawBarRef}
          className="absolute inset-y-0 left-0 bg-rose-500/35"
          style={{ width: "0%" }}
        />
        {/* Output bar (foreground cyan) */}
        <div
          ref={outBarRef}
          className="absolute inset-y-0 left-0 bg-cyan-500 dark:bg-cyan-400"
          style={{ width: "0%" }}
        />
        {/* Threshold markers */}
        <div
          className="absolute inset-y-0 w-0.5 bg-amber-500"
          style={{ left: `${minLeft}%` }}
          title={`Min ${Math.round(minLeft)}%`}
        />
        {!config.hair_trigger_digital && (
          <div
            className="absolute inset-y-0 w-0.5 bg-emerald-500"
            style={{ left: `${maxLeft}%` }}
            title={`Max ${Math.round(maxLeft)}%`}
          />
        )}
      </div>
    </div>
  );
}
