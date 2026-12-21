import { useEffect, useRef, type MutableRefObject } from "react";
import { useI18n } from "../i18n";
import type { ResolvedTheme, StickConfig, StickSide, TelemetryFrame } from "../types/protocol";

export type StickViewMode = "raw" | "corrected" | "overlay";

interface StickVisualizerProps {
  telemetryRef: MutableRefObject<TelemetryFrame>;
  side: StickSide;
  mode: StickViewMode;
  config: StickConfig;
  theme: ResolvedTheme;
  showTrail?: boolean;
  title?: string;
  subtitle?: string;
  size?: number;
}

const TRAIL_LEN = 28;

export function StickVisualizer({
  telemetryRef,
  side,
  mode,
  config,
  theme,
  showTrail = true,
  title,
  subtitle,
  size = 250,
}: StickVisualizerProps) {
  const { t } = useI18n();
  const wrapperRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const xLabelRef = useRef<HTMLSpanElement>(null);
  const yLabelRef = useRef<HTMLSpanElement>(null);
  const magLabelRef = useRef<HTMLSpanElement>(null);

  const configRef = useRef(config);
  configRef.current = config;
  const themeRef = useRef(theme);
  themeRef.current = theme;
  const showTrailRef = useRef(showTrail);
  showTrailRef.current = showTrail;
  const modeRef = useRef(mode);
  modeRef.current = mode;
  const sideRef = useRef(side);
  sideRef.current = side;

  useEffect(() => {
    const canvas = canvasRef.current;
    const wrapper = wrapperRef.current;
    if (!canvas || !wrapper) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    // Buffers circulares preasignados (cero GC en 60 fps).
    const rawTrailX = new Float32Array(TRAIL_LEN);
    const rawTrailY = new Float32Array(TRAIL_LEN);
    const corrTrailX = new Float32Array(TRAIL_LEN);
    const corrTrailY = new Float32Array(TRAIL_LEN);
    let trailHead = 0;
    let trailCount = 0;
    let cssW = size;
    let cssH = size;

    const resize = () => {
      const rect = wrapper.getBoundingClientRect();
      const s = Math.max(160, Math.min(rect.width || size, size + 80));
      cssW = s;
      cssH = s;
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
    const draw = () => {
      const frame = telemetryRef.current;
      const cfg = configRef.current;
      const isDark = themeRef.current === "dark";
      const curMode = modeRef.current;
      const isLeft = sideRef.current === "left";

      const rx = isLeft ? frame.raw_lx : frame.raw_rx;
      const ry = isLeft ? frame.raw_ly : frame.raw_ry;
      const cxVal = isLeft ? frame.lx : frame.rx;
      const cyVal = isLeft ? frame.ly : frame.ry;

      rawTrailX[trailHead] = rx;
      rawTrailY[trailHead] = ry;
      corrTrailX[trailHead] = cxVal;
      corrTrailY[trailHead] = cyVal;
      trailHead = (trailHead + 1) % TRAIL_LEN;
      if (trailCount < TRAIL_LEN) trailCount += 1;

      // Actualización DOM directa (sin setState).
      const dispX = curMode === "raw" ? rx : cxVal;
      const dispY = curMode === "raw" ? ry : cyVal;
      const dispMag = Math.hypot(dispX, dispY);
      if (xLabelRef.current) xLabelRef.current.textContent = dispX >= 0 ? `+${dispX.toFixed(3)}` : dispX.toFixed(3);
      if (yLabelRef.current) yLabelRef.current.textContent = dispY >= 0 ? `+${dispY.toFixed(3)}` : dispY.toFixed(3);
      if (magLabelRef.current) magLabelRef.current.textContent = dispMag.toFixed(3);

      // Paleta adaptativa por tema.
      const bg = isDark ? "#09090b" : "#f8fafc";
      const ring = isDark ? "#27272a" : "#cbd5e1";
      const ringInner = isDark ? "rgba(63,63,70,0.45)" : "rgba(148,163,184,0.45)";
      const axis = isDark ? "rgba(113,113,122,0.35)" : "rgba(100,116,139,0.35)";
      const outerStroke = isDark ? "rgba(250,204,21,0.35)" : "rgba(217,119,6,0.4)";
      const dzFill = isDark ? "rgba(34,211,238,0.10)" : "rgba(8,145,178,0.09)";
      const dzStroke = isDark ? "rgba(34,211,238,0.60)" : "rgba(8,145,178,0.65)";
      const rawColor = isDark ? "#fb7185" : "#e11d48";
      const rawRgb = isDark ? "251,113,133" : "225,29,72";
      const corrColor = isDark ? "#22d3ee" : "#0891b2";
      const corrRgb = isDark ? "34,211,238" : "8,145,178";
      const labelColor = isDark ? "#71717a" : "#64748b";
      const centerMark = isDark ? "#f59e0b" : "#d97706";

      const w = cssW;
      const h = cssH;
      const midX = w / 2;
      const midY = h / 2;
      const radius = Math.min(w, h) * 0.42;

      ctx.clearRect(0, 0, w, h);

      // Fondo circular
      ctx.beginPath();
      ctx.arc(midX, midY, radius, 0, Math.PI * 2);
      ctx.fillStyle = bg;
      ctx.fill();
      ctx.lineWidth = 1.5;
      ctx.strokeStyle = ring;
      ctx.stroke();

      // Grilla polar 25/50/75%
      ctx.lineWidth = 1;
      ctx.strokeStyle = ringInner;
      for (const f of [0.25, 0.5, 0.75]) {
        ctx.beginPath();
        ctx.arc(midX, midY, radius * f, 0, Math.PI * 2);
        ctx.stroke();
      }

      // Ejes X/Y
      ctx.beginPath();
      ctx.moveTo(midX - radius, midY);
      ctx.lineTo(midX + radius, midY);
      ctx.moveTo(midX, midY - radius);
      ctx.lineTo(midX, midY + radius);
      ctx.strokeStyle = axis;
      ctx.stroke();

      // Outer deadzone ring si < 0.999
      if (cfg.outer_deadzone < 0.999) {
        ctx.save();
        ctx.setLineDash([4, 4]);
        ctx.beginPath();
        ctx.arc(midX, midY, radius * Math.max(0.5, Math.min(1, cfg.outer_deadzone)), 0, Math.PI * 2);
        ctx.strokeStyle = outerStroke;
        ctx.lineWidth = 1.25;
        ctx.stroke();
        ctx.restore();
      }

      // Deadzone interior (solo en corrected/overlay)
      if (curMode !== "raw") {
        const dzX = Math.max(0.005, cfg.deadzone_x);
        const dzY = cfg.deadzone_mode === "Elliptical" ? Math.max(0.005, cfg.deadzone_y) : dzX;
        ctx.beginPath();
        ctx.ellipse(midX, midY, dzX * radius, dzY * radius, 0, 0, Math.PI * 2);
        ctx.fillStyle = dzFill;
        ctx.fill();
        ctx.strokeStyle = dzStroke;
        ctx.lineWidth = 1.5;
        ctx.stroke();
      }

      // Cruz de centro calibrado en modo raw/overlay
      if (curMode !== "corrected" && (Math.abs(cfg.center_x) > 0.002 || Math.abs(cfg.center_y) > 0.002)) {
        const ox = midX + cfg.center_x * radius;
        const oy = midY + cfg.center_y * radius;
        ctx.strokeStyle = centerMark;
        ctx.lineWidth = 1.5;
        ctx.beginPath();
        ctx.moveTo(ox - 5, oy);
        ctx.lineTo(ox + 5, oy);
        ctx.moveTo(ox, oy - 5);
        ctx.lineTo(ox, oy + 5);
        ctx.stroke();
      }

      // Etiquetas cardinales sutiles
      ctx.font = "10px Inter, Segoe UI, sans-serif";
      ctx.fillStyle = labelColor;
      ctx.textAlign = "center";
      ctx.fillText("-1", midX, midY - radius - 5);
      ctx.fillText("+1", midX, midY + radius + 12);
      ctx.textAlign = "left";
      ctx.fillText("+1", midX + radius + 4, midY + 3);
      ctx.textAlign = "right";
      ctx.fillText("-1", midX - radius - 4, midY + 3);

      // Estela
      const drawTrail = (tx: Float32Array, ty: Float32Array, rgb: string) => {
        if (!showTrailRef.current || trailCount < 2) return;
        for (let i = 1; i < trailCount; i++) {
          const prevIdx = (trailHead - trailCount + i - 1 + TRAIL_LEN) % TRAIL_LEN;
          const idx = (trailHead - trailCount + i + TRAIL_LEN) % TRAIL_LEN;
          const alpha = (i / trailCount) * 0.5;
          ctx.beginPath();
          ctx.moveTo(midX + tx[prevIdx] * radius, midY + ty[prevIdx] * radius);
          ctx.lineTo(midX + tx[idx] * radius, midY + ty[idx] * radius);
          ctx.strokeStyle = `rgba(${rgb},${alpha.toFixed(3)})`;
          ctx.lineWidth = 1.2 + (i / trailCount) * 1.6;
          ctx.stroke();
        }
      };

      // Vector + punto
      const drawPoint = (px: number, py: number, color: string, rgb: string, solid: boolean) => {
        const sx = midX + px * radius;
        const sy = midY + py * radius;
        ctx.beginPath();
        ctx.moveTo(midX, midY);
        ctx.lineTo(sx, sy);
        ctx.strokeStyle = `rgba(${rgb},0.55)`;
        ctx.lineWidth = 1.6;
        ctx.stroke();

        ctx.beginPath();
        ctx.arc(sx, sy, solid ? 7 : 5.5, 0, Math.PI * 2);
        if (solid) {
          ctx.fillStyle = color;
          ctx.fill();
          ctx.lineWidth = 2;
          ctx.strokeStyle = isDark ? "#09090b" : "#ffffff";
          ctx.stroke();
        } else {
          ctx.fillStyle = `rgba(${rgb},0.25)`;
          ctx.fill();
          ctx.lineWidth = 2;
          ctx.strokeStyle = color;
          ctx.stroke();
        }
      };

      if (curMode === "raw") {
        drawTrail(rawTrailX, rawTrailY, rawRgb);
        drawPoint(rx, ry, rawColor, rawRgb, true);
      } else if (curMode === "corrected") {
        drawTrail(corrTrailX, corrTrailY, corrRgb);
        drawPoint(cxVal, cyVal, corrColor, corrRgb, true);
      } else {
        drawTrail(rawTrailX, rawTrailY, rawRgb);
        drawTrail(corrTrailX, corrTrailY, corrRgb);
        drawPoint(rx, ry, rawColor, rawRgb, false);
        drawPoint(cxVal, cyVal, corrColor, corrRgb, true);
      }

      rafId = requestAnimationFrame(draw);
    };

    rafId = requestAnimationFrame(draw);
    return () => {
      cancelAnimationFrame(rafId);
      ro.disconnect();
    };
  }, [size, telemetryRef]);

  const badgeClass =
    mode === "raw"
      ? "bg-rose-500/10 text-rose-600 dark:text-rose-400 border-rose-500/25"
      : mode === "corrected"
        ? "bg-cyan-500/10 text-cyan-700 dark:text-cyan-400 border-cyan-500/25"
        : "bg-slate-200/70 text-slate-700 dark:bg-zinc-800 dark:text-zinc-200 border-slate-300 dark:border-zinc-700";

  return (
    <div className="flex flex-col rounded-2xl border border-slate-200 bg-white p-4 shadow-sm transition-all duration-200 hover:border-cyan-500/40 dark:border-zinc-800 dark:bg-zinc-900/90 dark:hover:border-cyan-400/35">
      {(title || subtitle) && (
        <div className="mb-2 flex items-start justify-between gap-2">
          <div>
            {title && (
              <h3 className="text-sm font-semibold text-slate-900 dark:text-zinc-100">{title}</h3>
            )}
            {subtitle && (
              <p className="text-xs text-slate-500 dark:text-zinc-400">{subtitle}</p>
            )}
          </div>
          <span className={`shrink-0 rounded-full border px-2 py-0.5 text-[11px] font-medium ${badgeClass}`}>
            {mode === "raw" ? t("stick.raw") : mode === "corrected" ? t("stick.corrected") : t("stick.overlay")}
          </span>
        </div>
      )}

      <div ref={wrapperRef} className="flex w-full items-center justify-center py-1">
        <canvas ref={canvasRef} className="block" />
      </div>

      <div className="mt-2 grid grid-cols-3 gap-2 rounded-xl bg-slate-50 px-3 py-2 font-mono text-xs dark:bg-zinc-950/80">
        <div className="flex flex-col items-center">
          <span className="text-[10px] font-sans uppercase tracking-wide text-slate-500 dark:text-zinc-500">X</span>
          <span ref={xLabelRef} className="font-semibold text-slate-800 dark:text-zinc-100">+0.000</span>
        </div>
        <div className="flex flex-col items-center border-x border-slate-200 dark:border-zinc-800">
          <span className="text-[10px] font-sans uppercase tracking-wide text-slate-500 dark:text-zinc-500">Y</span>
          <span ref={yLabelRef} className="font-semibold text-slate-800 dark:text-zinc-100">+0.000</span>
        </div>
        <div className="flex flex-col items-center">
          <span className="text-[10px] font-sans uppercase tracking-wide text-slate-500 dark:text-zinc-500">{t("stick.magnitude")}</span>
          <span ref={magLabelRef} className="font-semibold text-cyan-600 dark:text-cyan-400">0.000</span>
        </div>
      </div>
    </div>
  );
}
