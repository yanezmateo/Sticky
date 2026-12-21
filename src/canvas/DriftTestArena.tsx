import { useEffect, useRef, useState, type MutableRefObject } from "react";
import { Crosshair, Eye, Play, RotateCcw, Square } from "lucide-react";
import { useI18n } from "../i18n";
import type { ResolvedTheme, StickSide, TelemetryFrame } from "../types/protocol";

interface DriftTestArenaProps {
  telemetryRef: MutableRefObject<TelemetryFrame>;
  theme: ResolvedTheme;
  demoMode: boolean;
  onToggleDemo: (enabled: boolean) => void;
}

export function DriftTestArena({
  telemetryRef,
  theme,
  demoMode,
  onToggleDemo,
}: DriftTestArenaProps) {
  const { t } = useI18n();
  const [side, setSide] = useState<StickSide>("right");
  const [holdingRaw, setHoldingRaw] = useState(false);

  const wrapperRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const avoidedRef = useRef<HTMLSpanElement>(null);
  const resetFlagRef = useRef(false);
  const holdingRawRef = useRef(false);
  holdingRawRef.current = holdingRaw;
  const sideRef = useRef<StickSide>(side);
  sideRef.current = side;
  const themeRef = useRef(theme);
  themeRef.current = theme;

  useEffect(() => {
    const canvas = canvasRef.current;
    const wrapper = wrapperRef.current;
    if (!canvas || !wrapper) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let cssW = 540;
    let cssH = 220;

    let rawX = 0;
    let rawY = 0;
    let corrX = 0;
    let corrY = 0;
    let driftAvoided = 0;
    let lastTs = performance.now();

    const resize = () => {
      const rect = wrapper.getBoundingClientRect();
      cssW = Math.max(260, rect.width || 540);
      cssH = 220;
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      canvas.width = Math.round(cssW * dpr);
      canvas.height = Math.round(cssH * dpr);
      canvas.style.width = `${cssW}px`;
      canvas.style.height = `${cssH}px`;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    };

    resize();
    const ro = new ResizeObserver(resize);
    ro.observe(wrapper);

    let rafId = 0;
    const speed = 135; // px/seg a deflexión completa

    const draw = (now: number) => {
      const dt = Math.min(0.05, Math.max(0.001, (now - lastTs) / 1000));
      lastTs = now;

      if (resetFlagRef.current) {
        rawX = 0;
        rawY = 0;
        corrX = 0;
        corrY = 0;
        driftAvoided = 0;
        resetFlagRef.current = false;
      }

      const frame = telemetryRef.current;
      const isLeft = sideRef.current === "left";
      const rx = isLeft ? frame.raw_lx : frame.raw_rx;
      const ry = isLeft ? frame.raw_ly : frame.raw_ry;
      const cx = isLeft ? frame.lx : frame.rx;
      const cy = isLeft ? frame.ly : frame.ry;

      const halfW = cssW / 2 - 18;
      const halfH = cssH / 2 - 18;

      if (frame.connected || frame.demo_mode) {
        rawX = Math.max(-halfW, Math.min(halfW, rawX + rx * speed * dt));
        rawY = Math.max(-halfH, Math.min(halfH, rawY + ry * speed * dt));
        corrX = Math.max(-halfW, Math.min(halfW, corrX + cx * speed * dt));
        corrY = Math.max(-halfH, Math.min(halfH, corrY + cy * speed * dt));

        // Acumula deriva evitada cuando la salida corregida es 0 pero el crudo se mueve.
        const rawStep = Math.hypot(rx, ry) * speed * dt;
        const corrStep = Math.hypot(cx, cy) * speed * dt;
        if (rawStep > corrStep) {
          driftAvoided += rawStep - corrStep;
        }
      }

      if (avoidedRef.current) {
        avoidedRef.current.textContent = `${Math.round(driftAvoided)} px`;
      }

      const isDark = themeRef.current === "dark";
      const showRawFocus = holdingRawRef.current;

      const bg = showRawFocus
        ? isDark
          ? "#180a0e"
          : "#fff1f2"
        : isDark
          ? "#09090b"
          : "#f8fafc";
      const gridColor = showRawFocus
        ? isDark
          ? "rgba(244,63,94,0.14)"
          : "rgba(225,29,72,0.12)"
        : isDark
          ? "rgba(63,63,70,0.45)"
          : "rgba(203,213,225,0.75)";
      const rawColor = isDark ? "#fb7185" : "#e11d48";
      const corrColor = isDark ? "#22d3ee" : "#0891b2";

      ctx.clearRect(0, 0, cssW, cssH);
      ctx.fillStyle = bg;
      ctx.beginPath();
      ctx.roundRect(0, 0, cssW, cssH, 14);
      ctx.fill();

      // Grilla de horizonte tipo cámara FPS
      const midX = cssW / 2;
      const midY = cssH / 2;
      ctx.strokeStyle = gridColor;
      ctx.lineWidth = 1;
      const spacing = 36;
      for (let x = midX % spacing; x < cssW; x += spacing) {
        ctx.beginPath();
        ctx.moveTo(x, 0);
        ctx.lineTo(x, cssH);
        ctx.stroke();
      }
      for (let y = midY % spacing; y < cssH; y += spacing) {
        ctx.beginPath();
        ctx.moveTo(0, y);
        ctx.lineTo(cssW, y);
        ctx.stroke();
      }

      // Centro ideal (blanco)
      ctx.strokeStyle = isDark ? "rgba(161,161,170,0.35)" : "rgba(100,116,139,0.4)";
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.arc(midX, midY, 18, 0, Math.PI * 2);
      ctx.stroke();

      // Helper para dibujar mira
      const drawReticle = (x: number, y: number, color: string, label: string, primary: boolean) => {
        const px = midX + x;
        const py = midY + y;

        // Línea desde el origen
        ctx.save();
        ctx.globalAlpha = primary ? 0.55 : 0.25;
        ctx.setLineDash([4, 3]);
        ctx.strokeStyle = color;
        ctx.lineWidth = 1.25;
        ctx.beginPath();
        ctx.moveTo(midX, midY);
        ctx.lineTo(px, py);
        ctx.stroke();
        ctx.restore();

        ctx.save();
        ctx.globalAlpha = primary ? 1 : 0.45;
        ctx.strokeStyle = color;
        ctx.lineWidth = primary ? 2.2 : 1.5;
        ctx.beginPath();
        ctx.arc(px, py, primary ? 10 : 7, 0, Math.PI * 2);
        ctx.moveTo(px - 15, py);
        ctx.lineTo(px - 5, py);
        ctx.moveTo(px + 5, py);
        ctx.lineTo(px + 15, py);
        ctx.moveTo(px, py - 15);
        ctx.lineTo(px, py - 5);
        ctx.moveTo(px, py + 5);
        ctx.lineTo(px, py + 15);
        ctx.stroke();

        ctx.fillStyle = color;
        ctx.beginPath();
        ctx.arc(px, py, 2.2, 0, Math.PI * 2);
        ctx.fill();

        ctx.font = "600 10px Inter, Segoe UI, sans-serif";
        ctx.textAlign = "center";
        ctx.fillText(label, px, py - 18);
        ctx.restore();
      };

      drawReticle(rawX, rawY, rawColor, t("arena.uncorrected"), showRawFocus);
      drawReticle(corrX, corrY, corrColor, t("arena.corrected"), !showRawFocus);

      if (showRawFocus) {
        ctx.fillStyle = rawColor;
        ctx.font = "600 11px Inter, Segoe UI, sans-serif";
        ctx.textAlign = "left";
        ctx.fillText(t("arena.comparingRaw"), 14, 22);
      }

      rafId = requestAnimationFrame(draw);
    };

    rafId = requestAnimationFrame(draw);
    return () => {
      cancelAnimationFrame(rafId);
      ro.disconnect();
    };
  }, [t, telemetryRef]);

  return (
    <div className="rounded-2xl border border-slate-200 bg-white p-4 shadow-sm transition-colors duration-200 dark:border-zinc-800 dark:bg-zinc-900/90">
      <div className="mb-3 flex flex-wrap items-start justify-between gap-3">
        <div className="flex items-start gap-2.5">
          <div className="mt-0.5 rounded-lg bg-cyan-500/10 p-2 text-cyan-600 dark:text-cyan-400">
            <Crosshair className="h-4 w-4" />
          </div>
          <div>
            <h3 className="text-sm font-semibold text-slate-900 dark:text-zinc-100">
              {t("arena.title")}
            </h3>
            <p className="text-xs text-slate-500 dark:text-zinc-400">{t("arena.subtitle")}</p>
          </div>
        </div>

        <div className="flex items-center gap-1 rounded-xl border border-slate-200 bg-slate-100 p-1 text-xs dark:border-zinc-800 dark:bg-zinc-950">
          <button
            type="button"
            onClick={() => {
              setSide("left");
              resetFlagRef.current = true;
            }}
            className={`cursor-pointer rounded-lg px-2.5 py-1 font-medium transition-all ${
              side === "left"
                ? "bg-white text-cyan-700 shadow-xs dark:bg-zinc-800 dark:text-cyan-400"
                : "text-slate-600 hover:text-slate-900 dark:text-zinc-400 dark:hover:text-zinc-200"
            }`}
          >
            L3
          </button>
          <button
            type="button"
            onClick={() => {
              setSide("right");
              resetFlagRef.current = true;
            }}
            className={`cursor-pointer rounded-lg px-2.5 py-1 font-medium transition-all ${
              side === "right"
                ? "bg-white text-cyan-700 shadow-xs dark:bg-zinc-800 dark:text-cyan-400"
                : "text-slate-600 hover:text-slate-900 dark:text-zinc-400 dark:hover:text-zinc-200"
            }`}
          >
            R3
          </button>
        </div>
      </div>

      <div ref={wrapperRef} className="w-full overflow-hidden rounded-xl border border-slate-200 dark:border-zinc-800">
        <canvas ref={canvasRef} className="block w-full" />
      </div>

      <div className="mt-3 flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onPointerDown={() => setHoldingRaw(true)}
            onPointerUp={() => setHoldingRaw(false)}
            onPointerLeave={() => setHoldingRaw(false)}
            onPointerCancel={() => setHoldingRaw(false)}
            onKeyDown={(e) => {
              if (e.key === " " || e.key === "Enter") setHoldingRaw(true);
            }}
            onKeyUp={() => setHoldingRaw(false)}
            className={`inline-flex cursor-pointer items-center gap-1.5 rounded-xl border px-3 py-1.5 text-xs font-medium transition-all active:scale-[0.98] ${
              holdingRaw
                ? "border-rose-500 bg-rose-500 text-white shadow-sm"
                : "border-rose-500/30 bg-rose-500/10 text-rose-600 hover:bg-rose-500/20 dark:text-rose-400"
            }`}
          >
            <Eye className="h-3.5 w-3.5" />
            {holdingRaw ? t("arena.comparingRaw") : t("arena.holdToCompare")}
          </button>

          <button
            type="button"
            onClick={() => {
              resetFlagRef.current = true;
            }}
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl border border-slate-200 bg-slate-50 px-3 py-1.5 text-xs font-medium text-slate-700 transition-all hover:bg-slate-100 active:scale-[0.98] dark:border-zinc-700 dark:bg-zinc-800/80 dark:text-zinc-200 dark:hover:bg-zinc-800"
          >
            <RotateCcw className="h-3.5 w-3.5" />
            {t("arena.reset")}
          </button>

          <button
            type="button"
            onClick={() => onToggleDemo(!demoMode)}
            className={`inline-flex cursor-pointer items-center gap-1.5 rounded-xl border px-3 py-1.5 text-xs font-medium transition-all active:scale-[0.98] ${
              demoMode
                ? "border-amber-500/40 bg-amber-500/15 text-amber-700 dark:text-amber-300"
                : "border-slate-200 bg-slate-50 text-slate-700 hover:border-cyan-500/40 dark:border-zinc-700 dark:bg-zinc-800/80 dark:text-zinc-200"
            }`}
          >
            {demoMode ? <Square className="h-3 w-3 fill-current" /> : <Play className="h-3 w-3 fill-current" />}
            {demoMode ? t("arena.demoOn") : t("arena.demoOff")}
          </button>
        </div>

        <div className="flex items-center gap-2 rounded-xl bg-cyan-500/10 px-3 py-1.5 text-xs">
          <span className="text-slate-600 dark:text-zinc-400">{t("arena.driftAvoided")}:</span>
          <span ref={avoidedRef} className="font-mono font-semibold text-cyan-700 dark:text-cyan-400">
            0 px
          </span>
        </div>
      </div>
    </div>
  );
}
