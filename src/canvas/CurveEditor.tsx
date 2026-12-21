import { useEffect, useRef, type MutableRefObject, type PointerEvent as ReactPointerEvent } from "react";
import type { ResolvedTheme, StickConfig, StickSide, TelemetryFrame } from "../types/protocol";

interface CurveEditorProps {
  config: StickConfig;
  telemetryRef: MutableRefObject<TelemetryFrame>;
  side: StickSide;
  theme: ResolvedTheme;
  onChangeGamma: (gamma: number) => void;
}

function evalCurve(x: number, cfg: StickConfig): number {
  const dz = Math.max(0, Math.min(0.45, cfg.deadzone_x));
  const outer = Math.max(0.5, Math.min(1.0, cfg.outer_deadzone));
  if (x <= dz) return 0;
  const norm = Math.max(0, Math.min(1, (x - dz) / Math.max(outer - dz, 0.001)));
  const curved = Math.pow(norm, Math.max(0.4, Math.min(3.0, cfg.response_gamma)));
  if (cfg.anti_deadzone > 0) {
    return cfg.anti_deadzone + curved * (1 - cfg.anti_deadzone);
  }
  return curved;
}

export function CurveEditor({
  config,
  telemetryRef,
  side,
  theme,
  onChangeGamma,
}: CurveEditorProps) {
  const wrapperRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const draggingRef = useRef(false);

  const configRef = useRef(config);
  configRef.current = config;
  const themeRef = useRef(theme);
  themeRef.current = theme;
  const sideRef = useRef(side);
  sideRef.current = side;

  useEffect(() => {
    const canvas = canvasRef.current;
    const wrapper = wrapperRef.current;
    if (!canvas || !wrapper) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let cssW = 320;
    let cssH = 220;

    const resize = () => {
      const rect = wrapper.getBoundingClientRect();
      cssW = Math.max(220, rect.width || 320);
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
    const draw = () => {
      const cfg = configRef.current;
      const isDark = themeRef.current === "dark";
      const frame = telemetryRef.current;
      const isLeft = sideRef.current === "left";

      const padL = 32;
      const padR = 14;
      const padT = 14;
      const padB = 26;
      const gw = cssW - padL - padR;
      const gh = cssH - padT - padB;

      const bg = isDark ? "#09090b" : "#f8fafc";
      const grid = isDark ? "rgba(63,63,70,0.55)" : "rgba(203,213,225,0.85)";
      const diag = isDark ? "rgba(113,113,122,0.45)" : "rgba(148,163,184,0.7)";
      const dzFill = isDark ? "rgba(244,63,94,0.12)" : "rgba(225,29,72,0.09)";
      const antiDzLine = isDark ? "rgba(250,204,21,0.55)" : "rgba(217,119,6,0.6)";
      const curveColor = isDark ? "#22d3ee" : "#0891b2";
      const curveFill = isDark ? "rgba(34,211,238,0.10)" : "rgba(8,145,178,0.10)";
      const text = isDark ? "#a1a1aa" : "#64748b";

      const toX = (v: number) => padL + v * gw;
      const toY = (v: number) => padT + (1 - v) * gh;

      ctx.clearRect(0, 0, cssW, cssH);
      ctx.fillStyle = bg;
      ctx.beginPath();
      ctx.roundRect(0, 0, cssW, cssH, 12);
      ctx.fill();

      // Grid 25%
      ctx.strokeStyle = grid;
      ctx.lineWidth = 1;
      for (const f of [0, 0.25, 0.5, 0.75, 1]) {
        const x = toX(f);
        const y = toY(f);
        ctx.beginPath();
        ctx.moveTo(x, padT);
        ctx.lineTo(x, padT + gh);
        ctx.moveTo(padL, y);
        ctx.lineTo(padL + gw, y);
        ctx.stroke();
      }

      // Shaded deadzone band
      if (cfg.deadzone_x > 0) {
        ctx.fillStyle = dzFill;
        ctx.fillRect(padL, padT, Math.min(1, cfg.deadzone_x) * gw, gh);
      }

      // Anti-deadzone baseline
      if (cfg.anti_deadzone > 0) {
        ctx.save();
        ctx.setLineDash([4, 4]);
        ctx.strokeStyle = antiDzLine;
        ctx.lineWidth = 1.25;
        ctx.beginPath();
        ctx.moveTo(padL, toY(cfg.anti_deadzone));
        ctx.lineTo(padL + gw, toY(cfg.anti_deadzone));
        ctx.stroke();
        ctx.restore();
      }

      // Linear reference
      ctx.save();
      ctx.setLineDash([3, 4]);
      ctx.strokeStyle = diag;
      ctx.lineWidth = 1.25;
      ctx.beginPath();
      ctx.moveTo(toX(0), toY(0));
      ctx.lineTo(toX(1), toY(1));
      ctx.stroke();
      ctx.restore();

      // Curve fill
      ctx.beginPath();
      ctx.moveTo(toX(0), toY(0));
      const steps = 64;
      for (let i = 0; i <= steps; i++) {
        const x = i / steps;
        const y = evalCurve(x, cfg);
        ctx.lineTo(toX(x), toY(y));
      }
      ctx.lineTo(toX(1), toY(0));
      ctx.closePath();
      ctx.fillStyle = curveFill;
      ctx.fill();

      // Curve stroke
      ctx.beginPath();
      for (let i = 0; i <= steps; i++) {
        const x = i / steps;
        const y = evalCurve(x, cfg);
        if (i === 0) ctx.moveTo(toX(x), toY(y));
        else ctx.lineTo(toX(x), toY(y));
      }
      ctx.strokeStyle = curveColor;
      ctx.lineWidth = 2.5;
      ctx.stroke();

      // Live deflection dot
      const rawX = isLeft ? frame.raw_lx : frame.raw_rx;
      const rawY = isLeft ? frame.raw_ly : frame.raw_ry;
      const rIn = Math.min(1, Math.hypot(rawX, rawY));
      const rOut = evalCurve(rIn, cfg);
      const px = toX(rIn);
      const py = toY(rOut);
      ctx.beginPath();
      ctx.arc(px, py, 5.5, 0, Math.PI * 2);
      ctx.fillStyle = curveColor;
      ctx.fill();
      ctx.lineWidth = 2;
      ctx.strokeStyle = isDark ? "#09090b" : "#ffffff";
      ctx.stroke();

      // Axis labels
      ctx.fillStyle = text;
      ctx.font = "10px Inter, Segoe UI, sans-serif";
      ctx.textAlign = "right";
      ctx.fillText("100%", padL - 5, padT + 4);
      ctx.fillText("50%", padL - 5, padT + gh / 2 + 3);
      ctx.fillText("0%", padL - 5, padT + gh + 3);
      ctx.textAlign = "center";
      ctx.fillText("0%", padL, cssH - 8);
      ctx.fillText("50%", padL + gw / 2, cssH - 8);
      ctx.fillText("100%", padL + gw - 4, cssH - 8);

      // Gamma readout inside canvas
      ctx.textAlign = "left";
      ctx.fillStyle = isDark ? "#e4e4e7" : "#0f172a";
      ctx.font = "600 11px Inter, Segoe UI, sans-serif";
      ctx.fillText(`γ = ${cfg.response_gamma.toFixed(2)}`, padL + 8, padT + 15);

      rafId = requestAnimationFrame(draw);
    };

    rafId = requestAnimationFrame(draw);
    return () => {
      cancelAnimationFrame(rafId);
      ro.disconnect();
    };
  }, [telemetryRef]);

  const updateGammaFromPointer = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const relY = Math.max(0.02, Math.min(0.98, (e.clientY - rect.top) / rect.height));
    // Arriba -> curva agresiva (gamma bajo), abajo -> curva de precisión (gamma alto).
    const gamma = Math.max(0.4, Math.min(3.0, 0.4 + relY * 2.6));
    onChangeGamma(Math.round(gamma * 20) / 20);
  };

  return (
    <div ref={wrapperRef} className="w-full">
      <canvas
        ref={canvasRef}
        className="block w-full cursor-ns-resize touch-none select-none rounded-xl border border-slate-200 dark:border-zinc-800"
        onPointerDown={(e) => {
          draggingRef.current = true;
          e.currentTarget.setPointerCapture(e.pointerId);
          updateGammaFromPointer(e);
        }}
        onPointerMove={(e) => {
          if (draggingRef.current) updateGammaFromPointer(e);
        }}
        onPointerUp={(e) => {
          draggingRef.current = false;
          if (e.currentTarget.hasPointerCapture(e.pointerId)) {
            e.currentTarget.releasePointerCapture(e.pointerId);
          }
        }}
      />
    </div>
  );
}
