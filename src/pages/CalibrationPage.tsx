import { useCallback, useEffect, useRef, useState, type MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  AlertTriangle,
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  CheckCircle2,
  Compass,
  Play,
  RotateCcw,
  SkipForward,
  XCircle,
} from "lucide-react";
import { useI18n } from "../i18n";
import type {
  CalibrationReport,
  Profile,
  ResolvedTheme,
  RestResult,
  StickHealth,
  StickSide,
  TelemetryFrame,
} from "../types/protocol";

interface CalibrationPageProps {
  telemetryRef: MutableRefObject<TelemetryFrame>;
  hasSignal: boolean;
  theme: ResolvedTheme;
  onApplyToActive: (side: StickSide, report: CalibrationReport) => Promise<void>;
  onApplyToAll: (side: StickSide, report: CalibrationReport) => Promise<void>;
  onToggleDemo: (enabled: boolean) => void;
}

type WizardPhase = "idle" | "rest" | "hysteresis" | "circularity" | "done";
type HystSubPhase = "push" | "hold" | "wait_release" | "release";

const DIRS: { key: string; dx: number; dy: number; icon: typeof ArrowUp; angle: number }[] = [
  { key: "cal.dirUp", dx: 0, dy: -1, icon: ArrowUp, angle: -Math.PI / 2 },
  { key: "cal.dirDown", dx: 0, dy: 1, icon: ArrowDown, angle: Math.PI / 2 },
  { key: "cal.dirLeft", dx: -1, dy: 0, icon: ArrowLeft, angle: Math.PI },
  { key: "cal.dirRight", dx: 1, dy: 0, icon: ArrowRight, angle: 0 },
];

const SECTORS = 36;
const POLL_INTERVAL_MS = 50;
const REST_DURATION_MS = 3000;
const PUSH_THRESHOLD = 0.6;
const HOLD_DROP_THRESHOLD = 0.48;
const HOLD_DURATION_MS = 500;
const WAIT_RELEASE_TIMEOUT_MS = 2500;
const RELEASE_DURATION_MS = 1000;
const CIRC_DURATION_MS = 5000;

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function LiveStickCanvas({
  telemetryRef,
  side,
  theme,
  size = 150,
  targetAngle = null,
  holdProgress = 0,
  selected = false,
  label,
  onClick,
}: {
  telemetryRef: MutableRefObject<TelemetryFrame>;
  side: StickSide;
  theme: ResolvedTheme;
  size?: number;
  targetAngle?: number | null;
  holdProgress?: number;
  selected?: boolean;
  label?: string;
  onClick?: () => void;
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const coordRef = useRef<HTMLDivElement>(null);
  const sideRef = useRef(side);
  sideRef.current = side;
  const themeRef = useRef(theme);
  themeRef.current = theme;
  const targetAngleRef = useRef(targetAngle);
  targetAngleRef.current = targetAngle;
  const holdProgressRef = useRef(holdProgress);
  holdProgressRef.current = holdProgress;

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = Math.round(size * dpr);
    canvas.height = Math.round(size * dpr);
    canvas.style.width = `${size}px`;
    canvas.style.height = `${size}px`;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    let rafId = 0;
    const draw = () => {
      const f = telemetryRef.current;
      const isLeft = sideRef.current === "left";
      const x = isLeft ? f.raw_lx : f.raw_rx;
      const y = isLeft ? f.raw_ly : f.raw_ry;
      const isDark = themeRef.current === "dark";
      const mid = size / 2;
      const radius = size * 0.4;

      ctx.clearRect(0, 0, size, size);

      // Outer circle
      ctx.beginPath();
      ctx.arc(mid, mid, radius, 0, Math.PI * 2);
      ctx.fillStyle = isDark ? "#09090b" : "#f8fafc";
      ctx.fill();
      ctx.strokeStyle = isDark ? "#3f3f46" : "#cbd5e1";
      ctx.lineWidth = 1.5;
      ctx.stroke();

      // Target direction wedge during hysteresis
      const angle = targetAngleRef.current;
      if (angle !== null) {
        ctx.beginPath();
        ctx.moveTo(mid, mid);
        ctx.arc(mid, mid, radius, angle - 0.55, angle + 0.55);
        ctx.closePath();
        ctx.fillStyle = isDark ? "rgba(34,211,238,0.18)" : "rgba(8,145,178,0.15)";
        ctx.fill();

        const hp = holdProgressRef.current;
        if (hp > 0) {
          ctx.beginPath();
          ctx.arc(mid, mid, radius + 4, -Math.PI / 2, -Math.PI / 2 + Math.PI * 2 * Math.min(1, hp));
          ctx.strokeStyle = isDark ? "#22d3ee" : "#0891b2";
          ctx.lineWidth = 3;
          ctx.stroke();
        }
      }

      // Crosshair
      ctx.beginPath();
      ctx.moveTo(mid - radius, mid);
      ctx.lineTo(mid + radius, mid);
      ctx.moveTo(mid, mid - radius);
      ctx.lineTo(mid, mid + radius);
      ctx.strokeStyle = isDark ? "rgba(113,113,122,0.35)" : "rgba(148,163,184,0.45)";
      ctx.lineWidth = 1;
      ctx.stroke();

      // Inner guide (0.6 threshold)
      ctx.beginPath();
      ctx.arc(mid, mid, radius * 0.6, 0, Math.PI * 2);
      ctx.setLineDash([3, 3]);
      ctx.strokeStyle = isDark ? "rgba(113,113,122,0.4)" : "rgba(148,163,184,0.5)";
      ctx.stroke();
      ctx.setLineDash([]);

      // Live dot
      const px = mid + Math.max(-1.05, Math.min(1.05, x)) * radius;
      const py = mid + Math.max(-1.05, Math.min(1.05, y)) * radius;
      const mag = Math.hypot(x, y);

      ctx.beginPath();
      ctx.moveTo(mid, mid);
      ctx.lineTo(px, py);
      ctx.strokeStyle = isDark ? "rgba(34,211,238,0.55)" : "rgba(8,145,178,0.55)";
      ctx.lineWidth = 1.5;
      ctx.stroke();

      ctx.beginPath();
      ctx.arc(px, py, mag > 0.6 ? 6.5 : 5, 0, Math.PI * 2);
      ctx.fillStyle =
        mag > 0.6
          ? isDark
            ? "#34d399"
            : "#059669"
          : isDark
            ? "#22d3ee"
            : "#0891b2";
      ctx.fill();
      ctx.strokeStyle = isDark ? "#09090b" : "#ffffff";
      ctx.lineWidth = 1.5;
      ctx.stroke();

      if (coordRef.current) {
        coordRef.current.textContent = `X: ${x >= 0 ? "+" : ""}${x.toFixed(2)}  Y: ${y >= 0 ? "+" : ""}${y.toFixed(2)}`;
      }

      rafId = window.requestAnimationFrame(draw);
    };

    rafId = window.requestAnimationFrame(draw);
    return () => window.cancelAnimationFrame(rafId);
  }, [size, telemetryRef]);

  const content = (
    <div className="flex flex-col items-center gap-1.5">
      {label && (
        <span
          className={`text-xs font-semibold ${
            selected
              ? "text-cyan-700 dark:text-cyan-300"
              : "text-slate-600 dark:text-zinc-400"
          }`}
        >
          {label}
        </span>
      )}
      <canvas ref={canvasRef} className="block" />
      <div
        ref={coordRef}
        className="font-mono text-[11px] text-slate-500 dark:text-zinc-400"
      >
        X: +0.00  Y: +0.00
      </div>
    </div>
  );

  if (onClick) {
    return (
      <button
        type="button"
        onClick={onClick}
        className={`cursor-pointer rounded-2xl border p-3 transition-all ${
          selected
            ? "border-cyan-500 bg-cyan-500/8 shadow-xs"
            : "border-slate-200 bg-slate-50/70 hover:border-cyan-500/40 dark:border-zinc-800 dark:bg-zinc-950/60"
        }`}
      >
        {content}
      </button>
    );
  }

  return content;
}

function CircularityCanvas({
  rMax,
  theme,
  size = 220,
  telemetryRef,
  liveSide,
}: {
  rMax: number[];
  theme: ResolvedTheme;
  size?: number;
  telemetryRef?: MutableRefObject<TelemetryFrame>;
  liveSide?: StickSide;
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const rMaxRef = useRef(rMax);
  rMaxRef.current = rMax;
  const themeRef = useRef(theme);
  themeRef.current = theme;
  const liveSideRef = useRef(liveSide);
  liveSideRef.current = liveSide;

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = Math.round(size * dpr);
    canvas.height = Math.round(size * dpr);
    canvas.style.width = `${size}px`;
    canvas.style.height = `${size}px`;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    const drawFrame = () => {
      const isDark = themeRef.current === "dark";
      const mid = size / 2;
      const radius = size * 0.4;
      const sectors = rMaxRef.current;

      ctx.clearRect(0, 0, size, size);

      // Base circle
      ctx.beginPath();
      ctx.arc(mid, mid, radius, 0, Math.PI * 2);
      ctx.fillStyle = isDark ? "#09090b" : "#f8fafc";
      ctx.fill();
      ctx.strokeStyle = isDark ? "#3f3f46" : "#cbd5e1";
      ctx.lineWidth = 1.5;
      ctx.stroke();

      // Inner guide
      ctx.beginPath();
      ctx.arc(mid, mid, radius * 0.7, 0, Math.PI * 2);
      ctx.setLineDash([3, 3]);
      ctx.strokeStyle = isDark ? "rgba(113,113,122,0.45)" : "rgba(148,163,184,0.6)";
      ctx.stroke();
      ctx.setLineDash([]);

      // 36 sector wedges
      for (let k = 0; k < SECTORS; k++) {
        const val = sectors[k] ?? 0;
        if (val <= 0) continue;
        const a0 = (k * 10 * Math.PI) / 180;
        const a1 = ((k + 1) * 10 * Math.PI) / 180;
        const rPx = Math.min(1.15, val) * radius;
        const err = Math.abs(val - 1);
        const color =
          err < 0.07
            ? isDark
              ? "rgba(34,211,238,0.45)"
              : "rgba(8,145,178,0.40)"
            : err < 0.14
              ? isDark
                ? "rgba(250,204,21,0.45)"
                : "rgba(217,119,6,0.40)"
              : isDark
                ? "rgba(251,113,133,0.48)"
                : "rgba(225,29,72,0.42)";

        ctx.beginPath();
        ctx.moveTo(mid, mid);
        ctx.arc(mid, mid, rPx, a0, a1);
        ctx.closePath();
        ctx.fillStyle = color;
        ctx.fill();
        ctx.strokeStyle = isDark ? "#22d3ee" : "#0891b2";
        ctx.lineWidth = 1;
        ctx.stroke();
      }

      // Ideal circle outline
      ctx.beginPath();
      ctx.arc(mid, mid, radius, 0, Math.PI * 2);
      ctx.strokeStyle = isDark ? "rgba(228,228,231,0.35)" : "rgba(15,23,42,0.28)";
      ctx.lineWidth = 1.25;
      ctx.stroke();

      // Live cursor dot during circularity capture
      if (telemetryRef && liveSideRef.current) {
        const f = telemetryRef.current;
        const isLeft = liveSideRef.current === "left";
        const x = isLeft ? f.raw_lx : f.raw_rx;
        const y = isLeft ? f.raw_ly : f.raw_ry;
        const px = mid + Math.max(-1.1, Math.min(1.1, x)) * radius;
        const py = mid + Math.max(-1.1, Math.min(1.1, y)) * radius;

        ctx.beginPath();
        ctx.arc(px, py, 6, 0, Math.PI * 2);
        ctx.fillStyle = isDark ? "#facc15" : "#d97706";
        ctx.fill();
        ctx.strokeStyle = isDark ? "#09090b" : "#ffffff";
        ctx.lineWidth = 1.5;
        ctx.stroke();
      }
    };

    if (!telemetryRef || !liveSide) {
      drawFrame();
      return;
    }

    let rafId = 0;
    const loop = () => {
      drawFrame();
      rafId = window.requestAnimationFrame(loop);
    };
    rafId = window.requestAnimationFrame(loop);
    return () => window.cancelAnimationFrame(rafId);
  }, [liveSide, rMax, size, telemetryRef, theme]);

  return <canvas ref={canvasRef} className="block" />;
}

export function CalibrationPage({
  telemetryRef,
  hasSignal,
  theme,
  onApplyToActive,
  onApplyToAll,
  onToggleDemo,
}: CalibrationPageProps) {
  const { t } = useI18n();
  const [side, setSide] = useState<StickSide>("right");
  const [phase, setPhase] = useState<WizardPhase>("idle");
  const [progress, setProgress] = useState(0);
  const [dirIdx, setDirIdx] = useState(0);
  const [hystSub, setHystSub] = useState<HystSubPhase>("push");
  const [holdPct, setHoldPct] = useState(0);
  const [sectorRMax, setSectorRMax] = useState<number[]>(() => new Array(SECTORS).fill(0));
  const [visitedCount, setVisitedCount] = useState(0);
  const [wrongStickDetected, setWrongStickDetected] = useState(false);
  const [reports, setReports] = useState<Record<StickSide, CalibrationReport | null>>({
    left: null,
    right: null,
  });
  const [appliedSides, setAppliedSides] = useState<Record<StickSide, boolean>>({
    left: false,
    right: false,
  });
  const report = reports[side];
  const appliedMsg = appliedSides[side];

  const restSamplesRef = useRef<[number, number][]>([]);
  const restResultRef = useRef<RestResult | null>(null);
  const hystResidualsRef = useRef<[number, number][]>([]);
  const hystReleaseSamplesRef = useRef<{ t: number; p: [number, number] }[]>([]);
  const circSamplesRef = useRef<[number, number][]>([]);
  const sectorsRef = useRef<number[]>(new Array(SECTORS).fill(0));
  const inFlightRef = useRef(false);
  const wrongStickTicksRef = useRef(0);

  const phaseStartRef = useRef<number>(0);
  const subStartRef = useRef<number>(0);
  const phaseRef = useRef<WizardPhase>(phase);
  phaseRef.current = phase;
  const dirIdxRef = useRef(dirIdx);
  dirIdxRef.current = dirIdx;
  const hystSubRef = useRef(hystSub);
  hystSubRef.current = hystSub;
  const sideRef = useRef(side);
  sideRef.current = side;

  const setPhaseSync = useCallback((next: WizardPhase) => {
    phaseRef.current = next;
    setPhase(next);
  }, []);

  const setDirIdxSync = useCallback((next: number) => {
    dirIdxRef.current = next;
    setDirIdx(next);
  }, []);

  const setHystSubSync = useCallback((next: HystSubPhase) => {
    hystSubRef.current = next;
    setHystSub(next);
  }, []);

  const stopCapture = useCallback(async () => {
    if (isTauriRuntime()) {
      await invoke("stop_calibration_capture").catch(() => {});
    }
  }, []);

  const handleSelectSide = useCallback(
    (nextSide: StickSide) => {
      if (phaseRef.current !== "idle" && phaseRef.current !== "done") return;
      sideRef.current = nextSide;
      setSide(nextSide);
      setWrongStickDetected(false);
      wrongStickTicksRef.current = 0;
      const savedReport = reports[nextSide];
      if (savedReport) {
        setSectorRMax(savedReport.circularity.r_max);
        setVisitedCount(savedReport.circularity.sectors_visited);
        setProgress(100);
        setPhaseSync("done");
      } else {
        setSectorRMax(new Array(SECTORS).fill(0));
        setVisitedCount(0);
        setProgress(0);
        setPhaseSync("idle");
      }
    },
    [reports, setPhaseSync],
  );

  const cancelWizard = useCallback(async () => {
    await stopCapture();
    setPhaseSync("idle");
    setProgress(0);
    setHoldPct(0);
    setDirIdxSync(0);
    setHystSubSync("push");
    setWrongStickDetected(false);
    wrongStickTicksRef.current = 0;
    setAppliedSides((prev) => ({ ...prev, [sideRef.current]: false }));
  }, [setDirIdxSync, setHystSubSync, setPhaseSync, stopCapture]);

  const finishCircularity = useCallback(async () => {
    await stopCapture();
    const rest = restSamplesRef.current;
    const hyst = hystResidualsRef.current;
    const circ = circSamplesRef.current;
    const currentSide = sideRef.current;
    if (isTauriRuntime()) {
      const res = await invoke<CalibrationReport>("analyze_calibration_full", {
        restSamples: rest,
        hysteresisResiduals: hyst,
        circularitySamples: circ,
      });
      setReports((prev) => ({ ...prev, [currentSide]: res }));
      setAppliedSides((prev) => ({ ...prev, [currentSide]: false }));
      setSectorRMax(res.circularity.r_max);
      setVisitedCount(res.circularity.sectors_visited);
    }
    setPhaseSync("done");
    setProgress(100);
    setWrongStickDetected(false);
  }, [setPhaseSync, stopCapture]);

  const advanceDirection = useCallback(() => {
    const nextDir = dirIdxRef.current + 1;
    hystReleaseSamplesRef.current = [];
    setHoldPct(0);
    if (nextDir >= DIRS.length) {
      circSamplesRef.current = [];
      sectorsRef.current = new Array(SECTORS).fill(0);
      setSectorRMax([...sectorsRef.current]);
      setVisitedCount(0);
      phaseStartRef.current = performance.now();
      setProgress(0);
      setPhaseSync("circularity");
    } else {
      setDirIdxSync(nextDir);
      setHystSubSync("push");
      subStartRef.current = 0;
      setProgress((nextDir / DIRS.length) * 100);
    }
  }, [setDirIdxSync, setHystSubSync, setPhaseSync]);

  const forceSkipDirection = useCallback(() => {
    const f = telemetryRef.current;
    const sample: [number, number] =
      sideRef.current === "left" ? [f.raw_lx, f.raw_ly] : [f.raw_rx, f.raw_ry];
    hystResidualsRef.current.push(sample);
    advanceDirection();
  }, [advanceDirection, telemetryRef]);

  const startWizard = useCallback(
    async (targetSide?: StickSide) => {
      const activeSide = targetSide ?? sideRef.current;
      sideRef.current = activeSide;
      if (targetSide) {
        setSide(activeSide);
      }
      setReports((prev) => ({ ...prev, [activeSide]: null }));
      setAppliedSides((prev) => ({ ...prev, [activeSide]: false }));
      setWrongStickDetected(false);
      wrongStickTicksRef.current = 0;
      restSamplesRef.current = [];
      restResultRef.current = null;
      hystResidualsRef.current = [];
      hystReleaseSamplesRef.current = [];
      circSamplesRef.current = [];
      sectorsRef.current = new Array(SECTORS).fill(0);
      setSectorRMax([...sectorsRef.current]);
      setVisitedCount(0);
      setDirIdxSync(0);
      setHystSubSync("push");
      setHoldPct(0);
      setProgress(0);
      phaseStartRef.current = performance.now();
      subStartRef.current = 0;

      if (isTauriRuntime()) {
        await invoke("start_calibration_capture").catch(() => {});
      }
      setPhaseSync("rest");
    },
    [setDirIdxSync, setHystSubSync, setPhaseSync],
  );

  useEffect(() => {
    if (phase === "idle" || phase === "done") return;

    const timer = window.setInterval(async () => {
      if (inFlightRef.current) return;
      inFlightRef.current = true;
      try {
        const now = performance.now();
        let samples: [number, number][] = [];
        if (isTauriRuntime()) {
          samples = await invoke<[number, number][]>("drain_calibration_samples", {
            stick: sideRef.current,
          }).catch(() => []);
        }
        const f = telemetryRef.current;
        if (samples.length === 0) {
          samples = [
            sideRef.current === "left" ? [f.raw_lx, f.raw_ly] : [f.raw_rx, f.raw_ry],
          ];
        }

        const curPhase = phaseRef.current;

        // Wrong-stick detection during active movement steps
        if (curPhase === "hysteresis" || curPhase === "circularity") {
          const selMag =
            sideRef.current === "left"
              ? Math.hypot(f.raw_lx, f.raw_ly)
              : Math.hypot(f.raw_rx, f.raw_ry);
          const othMag =
            sideRef.current === "left"
              ? Math.hypot(f.raw_rx, f.raw_ry)
              : Math.hypot(f.raw_lx, f.raw_ly);
          if (othMag > 0.45 && selMag < 0.25) {
            wrongStickTicksRef.current += 1;
            if (wrongStickTicksRef.current >= 6) {
              setWrongStickDetected(true);
            }
          } else if (selMag > 0.4) {
            wrongStickTicksRef.current = 0;
            setWrongStickDetected(false);
          }
        }

        if (curPhase === "rest") {
          restSamplesRef.current.push(...samples);
          const elapsed = now - phaseStartRef.current;
          setProgress(Math.min(100, (elapsed / REST_DURATION_MS) * 100));
          if (elapsed >= REST_DURATION_MS) {
            if (isTauriRuntime()) {
              restResultRef.current = await invoke<RestResult>("analyze_calibration_rest", {
                samples: restSamplesRef.current,
              }).catch(() => null);
            }
            if (phaseRef.current !== "rest") return;
            setDirIdxSync(0);
            setHystSubSync("push");
            setHoldPct(0);
            subStartRef.current = 0;
            setProgress(0);
            setPhaseSync("hysteresis");
          }
        } else if (curPhase === "hysteresis") {
          const latest = samples[samples.length - 1];
          const dir = DIRS[dirIdxRef.current];
          const rest = restResultRef.current ?? {
            cx: 0,
            cy: 0,
            std_x: 0,
            std_y: 0,
            noise_x: 0,
            noise_y: 0,
          };
          const proj = (latest[0] - rest.cx) * dir.dx + (latest[1] - rest.cy) * dir.dy;
          const nearCenter =
            Math.abs(latest[0] - rest.cx) < 0.35 && Math.abs(latest[1] - rest.cy) < 0.35;

          const baseIdx = dirIdxRef.current;
          const sub = hystSubRef.current;

          if (sub === "push") {
            setHoldPct(0);
            setProgress((baseIdx / DIRS.length) * 100);
            if (proj > PUSH_THRESHOLD) {
              setHystSubSync("hold");
              subStartRef.current = now;
            }
          } else if (sub === "hold") {
            if (proj <= HOLD_DROP_THRESHOLD) {
              setHystSubSync("push");
              setHoldPct(0);
              subStartRef.current = 0;
            } else {
              const held = now - subStartRef.current;
              const frac = Math.min(1, held / HOLD_DURATION_MS);
              setHoldPct(frac);
              setProgress(((baseIdx + frac * 0.35) / DIRS.length) * 100);
              if (held >= HOLD_DURATION_MS) {
                setHystSubSync("wait_release");
                subStartRef.current = now;
                hystReleaseSamplesRef.current = [];
              }
            }
          } else if (sub === "wait_release") {
            setHoldPct(1);
            setProgress(((baseIdx + 0.4) / DIRS.length) * 100);
            if (nearCenter || now - subStartRef.current >= WAIT_RELEASE_TIMEOUT_MS) {
              setHystSubSync("release");
              setHoldPct(0);
              subStartRef.current = now;
              hystReleaseSamplesRef.current = [];
              if (nearCenter) {
                for (const s of samples) {
                  hystReleaseSamplesRef.current.push({ t: now, p: s });
                }
              }
            }
          } else if (sub === "release") {
            if (nearCenter) {
              for (const s of samples) {
                hystReleaseSamplesRef.current.push({ t: now, p: s });
              }
            }
            const relElapsed = now - subStartRef.current;
            setProgress(
              ((baseIdx + 0.4 + Math.min(1, relElapsed / RELEASE_DURATION_MS) * 0.6) /
                DIRS.length) *
                100,
            );
            if (relElapsed >= RELEASE_DURATION_MS) {
              const stable = hystReleaseSamplesRef.current
                .filter((e) => now - e.t <= 400)
                .map((e) => e.p);
              const bucket = stable.length > 0 ? stable : [latest];
              let sx = 0;
              let sy = 0;
              for (const p of bucket) {
                sx += p[0];
                sy += p[1];
              }
              hystResidualsRef.current.push([sx / bucket.length, sy / bucket.length]);
              advanceDirection();
            }
          }
        } else if (curPhase === "circularity") {
          circSamplesRef.current.push(...samples);
          let changed = false;
          for (const [x, y] of samples) {
            const r = Math.hypot(x, y);
            if (r > 0.7) {
              let deg = (Math.atan2(y, x) * 180) / Math.PI;
              if (deg < 0) deg += 360;
              const k = Math.min(SECTORS - 1, Math.floor(deg / 10));
              if (r > sectorsRef.current[k]) {
                sectorsRef.current[k] = r;
                changed = true;
              }
            }
          }
          if (changed) {
            setSectorRMax([...sectorsRef.current]);
            setVisitedCount(sectorsRef.current.filter((v) => v > 0).length);
          }

          const elapsed = now - phaseStartRef.current;
          setProgress(Math.min(100, (elapsed / CIRC_DURATION_MS) * 100));
          if (elapsed >= CIRC_DURATION_MS) {
            await finishCircularity();
          }
        }
      } finally {
        inFlightRef.current = false;
      }
    }, POLL_INTERVAL_MS);

    return () => window.clearInterval(timer);
  }, [advanceDirection, finishCircularity, phase, setDirIdxSync, setHystSubSync, setPhaseSync, telemetryRef]);

  useEffect(() => {
    return () => {
      void stopCapture();
    };
  }, [stopCapture]);

  const healthMeta = (health: StickHealth) => {
    switch (health) {
      case "Healthy":
        return {
          label: t("cal.healthHealthy"),
          cls: "border-emerald-500/35 bg-emerald-500/15 text-emerald-700 dark:text-emerald-300",
        };
      case "Mild":
        return {
          label: t("cal.healthMild"),
          cls: "border-cyan-500/35 bg-cyan-500/15 text-cyan-700 dark:text-cyan-300",
        };
      case "Moderate":
        return {
          label: t("cal.healthModerate"),
          cls: "border-amber-500/35 bg-amber-500/15 text-amber-700 dark:text-amber-300",
        };
      case "Severe":
        return {
          label: t("cal.healthSevere"),
          cls: "border-rose-500/35 bg-rose-500/15 text-rose-700 dark:text-rose-300",
        };
    }
  };

  const oppositeSide: StickSide = side === "left" ? "right" : "left";
  const activeStickLabel = side === "left" ? t("stick.left") : t("stick.right");
  const ActiveDirIcon = DIRS[dirIdx]?.icon ?? ArrowUp;
  const steps = [
    { id: "rest", label: t("cal.step1") },
    { id: "hysteresis", label: t("cal.step2") },
    { id: "circularity", label: t("cal.step3") },
    { id: "done", label: t("cal.step4") },
  ];
  const stepIndex =
    phase === "rest" ? 0 : phase === "hysteresis" ? 1 : phase === "circularity" ? 2 : phase === "done" ? 3 : -1;
  const isIncomplete = report !== null && report.circularity.sectors_visited < 12;

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="text-xl font-bold tracking-tight text-slate-900 dark:text-zinc-100">
            {t("cal.title")}
          </h1>
          <p className="text-xs text-slate-500 dark:text-zinc-400">{t("cal.subtitle")}</p>
        </div>

        <div className="flex items-center gap-1 rounded-xl border border-slate-200 bg-white p-1 text-xs dark:border-zinc-800 dark:bg-zinc-900">
          <button
            type="button"
            disabled={phase !== "idle" && phase !== "done"}
            onClick={() => handleSelectSide("left")}
            className={`cursor-pointer rounded-lg px-3 py-1.5 font-medium transition-colors disabled:opacity-50 ${
              side === "left"
                ? "bg-cyan-500/15 text-cyan-700 dark:text-cyan-300"
                : "text-slate-600 dark:text-zinc-400"
            }`}
          >
            {t("stick.left")}
          </button>
          <button
            type="button"
            disabled={phase !== "idle" && phase !== "done"}
            onClick={() => handleSelectSide("right")}
            className={`cursor-pointer rounded-lg px-3 py-1.5 font-medium transition-colors disabled:opacity-50 ${
              side === "right"
                ? "bg-cyan-500/15 text-cyan-700 dark:text-cyan-300"
                : "text-slate-600 dark:text-zinc-400"
            }`}
          >
            {t("stick.right")}
          </button>
        </div>
      </div>

      {/* Stepper */}
      <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
        {steps.map((s, idx) => {
          const active = idx === stepIndex;
          const done = stepIndex > idx || phase === "done";
          return (
            <div
              key={s.id}
              className={`rounded-xl border px-3 py-2 text-xs font-medium transition-colors ${
                active
                  ? "border-cyan-500 bg-cyan-500/12 text-cyan-700 dark:text-cyan-300"
                  : done
                    ? "border-emerald-500/35 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
                    : "border-slate-200 bg-white text-slate-500 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-400"
              }`}
            >
              {s.label}
            </div>
          );
        })}
      </div>

      {/* Wrong stick alert */}
      {wrongStickDetected && (phase === "hysteresis" || phase === "circularity") && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-500/40 bg-amber-500/10 px-4 py-2.5 text-xs text-amber-800 dark:text-amber-300">
          <div className="flex items-start gap-2">
            <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
            <div>
              <div className="font-semibold">{t("cal.wrongStickTitle")}</div>
              <div className="opacity-90">{t("cal.wrongStickDesc")}</div>
            </div>
          </div>
          <button
            type="button"
            onClick={() => void startWizard(oppositeSide)}
            className="cursor-pointer rounded-lg bg-amber-600 px-3 py-1.5 font-semibold text-white hover:bg-amber-500"
          >
            {t("cal.switchStickRestart")} ({oppositeSide === "left" ? t("stick.left") : t("stick.right")})
          </button>
        </div>
      )}

      {/* Wizard Card */}
      <div data-tour="calibration-card" className="rounded-2xl border border-slate-200 bg-white p-6 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
        {phase !== "idle" && (
          <div className="mb-4 flex justify-center">
            <span className="inline-flex items-center gap-1.5 rounded-full border border-cyan-500/35 bg-cyan-500/10 px-3 py-1 text-xs font-semibold text-cyan-700 dark:text-cyan-300">
              {t("cal.calibratingStick")}: {activeStickLabel}
            </span>
          </div>
        )}

        {phase === "idle" && (
          <div className="flex flex-col items-center gap-5 py-4 text-center">
            <div className="rounded-2xl bg-cyan-500/10 p-3 text-cyan-600 dark:text-cyan-400">
              <Compass className="h-8 w-8" />
            </div>
            <div className="max-w-md space-y-1">
              <h2 className="text-base font-semibold text-slate-900 dark:text-zinc-100">
                {t("cal.calibratingStick")}: {activeStickLabel}
              </h2>
              <p className="text-xs text-slate-500 dark:text-zinc-400">
                {hasSignal ? `${t("cal.livePreviewHint")} ${t("cal.selectStickHint")}` : t("cal.needSignal")}
              </p>
            </div>

            {hasSignal && (
              <div className="flex flex-wrap items-center justify-center gap-4">
                {(["left", "right"] as const).map((s) => (
                  <div key={s} className="flex flex-col items-center gap-1.5">
                    <LiveStickCanvas
                      telemetryRef={telemetryRef}
                      side={s}
                      theme={theme}
                      size={130}
                      selected={side === s}
                      label={s === "left" ? t("stick.left") : t("stick.right")}
                      onClick={() => handleSelectSide(s)}
                    />
                    <span
                      className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                        reports[s]
                          ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                          : "bg-slate-200/80 text-slate-600 dark:bg-zinc-800 dark:text-zinc-400"
                      }`}
                    >
                      {reports[s] ? t("cal.calibratedBadge") : t("cal.notCalibratedBadge")}
                    </span>
                  </div>
                ))}
              </div>
            )}

            <div className="flex flex-wrap justify-center gap-2">
              {!hasSignal && (
                <button
                  type="button"
                  onClick={() => onToggleDemo(true)}
                  className="cursor-pointer rounded-xl border border-cyan-500/40 bg-cyan-500/10 px-4 py-2 text-xs font-semibold text-cyan-700 hover:bg-cyan-500/20 dark:text-cyan-300"
                >
                  {t("topbar.tryDemo")}
                </button>
              )}
              <button
                type="button"
                disabled={!hasSignal}
                onClick={() => void startWizard()}
                className="inline-flex cursor-pointer items-center gap-2 rounded-xl bg-cyan-600 px-5 py-2.5 text-sm font-semibold text-white shadow-sm transition-all hover:bg-cyan-500 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-45 dark:bg-cyan-500 dark:text-zinc-950"
              >
                <Play className="h-4 w-4 fill-current" />
                {t("cal.start")}
              </button>
            </div>
          </div>
        )}

        {phase === "rest" && (
          <div className="flex flex-col items-center gap-4 py-4 text-center">
            <h2 className="text-base font-semibold text-slate-900 dark:text-zinc-100">
              {t("cal.step1")}
            </h2>
            <p className="max-w-md text-sm text-slate-600 dark:text-zinc-300">
              {t("cal.restInstruction")}
            </p>
            <LiveStickCanvas telemetryRef={telemetryRef} side={side} theme={theme} size={156} />
            <div className="h-2.5 w-full max-w-md overflow-hidden rounded-full bg-slate-200 dark:bg-zinc-800">
              <div
                className="h-full bg-cyan-500 transition-all duration-75 dark:bg-cyan-400"
                style={{ width: `${progress}%` }}
              />
            </div>
            <button
              type="button"
              onClick={() => void cancelWizard()}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl border border-slate-300 px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-100 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
            >
              <XCircle className="h-3.5 w-3.5" />
              {t("cal.cancel")}
            </button>
          </div>
        )}

        {phase === "hysteresis" && (
          <div className="flex flex-col items-center gap-4 py-4 text-center">
            <div className="flex flex-wrap items-center justify-center gap-6">
              <div className="flex h-16 w-16 items-center justify-center rounded-2xl border border-cyan-500/40 bg-cyan-500/10 text-cyan-600 dark:text-cyan-400">
                <ActiveDirIcon className="h-8 w-8" />
              </div>
              <LiveStickCanvas
                telemetryRef={telemetryRef}
                side={side}
                theme={theme}
                size={168}
                targetAngle={hystSub === "push" || hystSub === "hold" ? DIRS[dirIdx].angle : null}
                holdProgress={holdPct}
              />
            </div>
            <div className="space-y-1">
              <div className="text-lg font-bold text-slate-900 dark:text-zinc-100">
                {hystSub === "release"
                  ? t("cal.hystRelease")
                  : hystSub === "wait_release"
                    ? t("cal.hystWaitRelease")
                    : `${hystSub === "hold" ? t("cal.hystHold") : t("cal.hystWaiting")} ${t(DIRS[dirIdx].key)}`}
              </div>
              <p className="max-w-md text-xs text-slate-500 dark:text-zinc-400">
                {t("cal.hystInstruction")} ({dirIdx + 1}/4)
              </p>
            </div>
            <div className="h-2.5 w-full max-w-md overflow-hidden rounded-full bg-slate-200 dark:bg-zinc-800">
              <div
                className="h-full bg-cyan-500 transition-all duration-75 dark:bg-cyan-400"
                style={{ width: `${progress}%` }}
              />
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={forceSkipDirection}
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl border border-amber-500/40 bg-amber-500/10 px-3 py-1.5 text-xs font-medium text-amber-700 hover:bg-amber-500/20 dark:text-amber-300"
              >
                <SkipForward className="h-3.5 w-3.5" />
                {t("cal.hystForceSkip")}
              </button>
              <button
                type="button"
                onClick={() => void cancelWizard()}
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl border border-slate-300 px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-100 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
              >
                <XCircle className="h-3.5 w-3.5" />
                {t("cal.cancel")}
              </button>
            </div>
          </div>
        )}

        {phase === "circularity" && (
          <div className="flex flex-col items-center gap-4 py-4 text-center">
            <p className="max-w-md text-sm text-slate-700 dark:text-zinc-200">
              {t("cal.circInstruction")}
            </p>
            <CircularityCanvas
              rMax={sectorRMax}
              theme={theme}
              size={220}
              telemetryRef={telemetryRef}
              liveSide={side}
            />
            <div className="font-mono text-xs text-slate-600 dark:text-zinc-400">
              {t("cal.circSectors")}: {visitedCount} / {SECTORS}
            </div>
            <div className="h-2.5 w-full max-w-md overflow-hidden rounded-full bg-slate-200 dark:bg-zinc-800">
              <div
                className="h-full bg-cyan-500 transition-all duration-75 dark:bg-cyan-400"
                style={{ width: `${progress}%` }}
              />
            </div>
            <button
              type="button"
              onClick={() => void cancelWizard()}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl border border-slate-300 px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-100 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
            >
              <XCircle className="h-3.5 w-3.5" />
              {t("cal.cancel")}
            </button>
          </div>
        )}

        {phase === "done" && report && (
          <div className="space-y-4">
            {isIncomplete && (
              <div className="flex items-start gap-2.5 rounded-xl border border-amber-500/40 bg-amber-500/10 p-3 text-xs text-amber-800 dark:text-amber-300">
                <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
                <div>
                  <div className="font-semibold">{t("cal.incompleteTitle")}</div>
                  <div className="opacity-90">{t("cal.incompleteDesc")}</div>
                </div>
              </div>
            )}

            <div className="grid grid-cols-1 gap-6 md:grid-cols-12">
              <div className="flex flex-col items-center justify-center gap-2 md:col-span-5">
                <CircularityCanvas rMax={report.circularity.r_max} theme={theme} size={230} />
                <div className="font-mono text-xs text-slate-500 dark:text-zinc-400">
                  {t("cal.circError")}:{" "}
                  <span className="font-semibold text-slate-900 dark:text-zinc-100">
                    {report.circularity.circularity_error_pct.toFixed(1)}%
                  </span>{" "}
                  ({report.circularity.sectors_visited}/{SECTORS})
                </div>
              </div>

              <div className="space-y-4 md:col-span-7">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <h2 className="text-base font-semibold text-slate-900 dark:text-zinc-100">
                    {t("cal.healthTitle")} — {activeStickLabel}
                  </h2>
                  <span
                    className={`rounded-full border px-3 py-1 text-xs font-semibold ${
                      isIncomplete
                        ? "border-amber-500/35 bg-amber-500/15 text-amber-700 dark:text-amber-300"
                        : healthMeta(report.diagnosis.health).cls
                    }`}
                  >
                    {isIncomplete
                      ? t("cal.incompleteTitle")
                      : healthMeta(report.diagnosis.health).label}
                  </span>
                </div>

                <div className="grid grid-cols-2 gap-3 text-xs">
                  <div className="rounded-xl bg-slate-50 p-3 dark:bg-zinc-950/70">
                    <div className="text-slate-500 dark:text-zinc-400">
                      {t("cal.recommendedDz")}
                    </div>
                    <div className="mt-1 font-mono text-sm font-semibold text-cyan-700 dark:text-cyan-400">
                      X: {(report.diagnosis.recommended_dz_x * 100).toFixed(1)}% · Y:{" "}
                      {(report.diagnosis.recommended_dz_y * 100).toFixed(1)}%
                    </div>
                  </div>
                  <div className="rounded-xl bg-slate-50 p-3 dark:bg-zinc-950/70">
                    <div className="text-slate-500 dark:text-zinc-400">
                      {t("cal.suggestedMode")}
                    </div>
                    <div className="mt-1 text-sm font-semibold text-slate-900 dark:text-zinc-100">
                      {report.diagnosis.suggested_mode === "Elliptical"
                        ? t("cal.modeElliptical")
                        : t("cal.modeRadial")}
                    </div>
                  </div>
                  <div className="rounded-xl bg-slate-50 p-3 dark:bg-zinc-950/70">
                    <div className="text-slate-500 dark:text-zinc-400">
                      {t("cal.centerOffset")}
                    </div>
                    <div className="mt-1 font-mono font-semibold text-slate-800 dark:text-zinc-200">
                      ({report.rest.cx.toFixed(3)}, {report.rest.cy.toFixed(3)})
                    </div>
                  </div>
                  <div className="rounded-xl bg-slate-50 p-3 dark:bg-zinc-950/70">
                    <div className="text-slate-500 dark:text-zinc-400">{t("cal.peakNoise")}</div>
                    <div className="mt-1 font-mono font-semibold text-slate-800 dark:text-zinc-200">
                      ({report.rest.noise_x.toFixed(3)}, {report.rest.noise_y.toFixed(3)})
                    </div>
                  </div>
                  <div className="rounded-xl bg-slate-50 p-3 dark:bg-zinc-950/70">
                    <div className="text-slate-500 dark:text-zinc-400">{t("cal.maxHyst")}</div>
                    <div className="mt-1 font-mono font-semibold text-slate-800 dark:text-zinc-200">
                      ({report.hysteresis.hyst_x.toFixed(3)}, {report.hysteresis.hyst_y.toFixed(3)})
                    </div>
                  </div>
                  <div className="rounded-xl bg-slate-50 p-3 dark:bg-zinc-950/70">
                    <div className="text-slate-500 dark:text-zinc-400">{t("cal.range")}</div>
                    <div className="mt-1 font-mono text-[11px] font-semibold text-slate-800 dark:text-zinc-200">
                      X[{report.circularity.min_x.toFixed(2)}, {report.circularity.max_x.toFixed(2)}]{" "}
                      Y[{report.circularity.min_y.toFixed(2)}, {report.circularity.max_y.toFixed(2)}]
                    </div>
                  </div>
                </div>

                {report.diagnosis.health === "Severe" && (
                  <div className="rounded-xl border border-rose-500/35 bg-rose-500/10 p-3 text-xs text-rose-700 dark:text-rose-300">
                    {t("cal.severeNote")}
                  </div>
                )}

                {appliedMsg && (
                  <div className="flex items-center gap-1.5 text-xs font-medium text-emerald-600 dark:text-emerald-400">
                    <CheckCircle2 className="h-4 w-4" />
                    {t("cal.applied")}
                  </div>
                )}

                <div className="flex flex-wrap gap-2 pt-1">
                  <button
                    type="button"
                    onClick={async () => {
                      await onApplyToActive(side, report);
                      setAppliedSides((prev) => ({ ...prev, [side]: true }));
                    }}
                    className="cursor-pointer rounded-xl bg-cyan-600 px-4 py-2 text-xs font-semibold text-white transition-colors hover:bg-cyan-500 active:scale-[0.98] dark:bg-cyan-500 dark:text-zinc-950"
                  >
                    {t("cal.applyActive")}
                  </button>
                  <button
                    type="button"
                    onClick={async () => {
                      await onApplyToAll(side, report);
                      setAppliedSides((prev) => ({ ...prev, [side]: true }));
                    }}
                    className="cursor-pointer rounded-xl border border-cyan-500/40 bg-cyan-500/10 px-4 py-2 text-xs font-semibold text-cyan-700 hover:bg-cyan-500/20 dark:text-cyan-300"
                  >
                    {t("cal.applyAll")}
                  </button>
                  <button
                    type="button"
                    onClick={() => handleSelectSide(oppositeSide)}
                    className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl border border-emerald-500/40 bg-emerald-500/10 px-3.5 py-2 text-xs font-semibold text-emerald-700 hover:bg-emerald-500/20 dark:text-emerald-300"
                  >
                    <Compass className="h-3.5 w-3.5" />
                    {t("cal.calibrateOtherStick")} {oppositeSide === "left" ? t("stick.left") : t("stick.right")}
                  </button>
                  <button
                    type="button"
                    onClick={() => void startWizard(side)}
                    className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl border border-slate-300 px-3 py-2 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-zinc-700 dark:text-zinc-200 dark:hover:bg-zinc-800"
                  >
                    <RotateCcw className="h-3.5 w-3.5" />
                    {t("cal.restart")}
                  </button>
                </div>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}

export function applyReportToProfile(
  profile: Profile,
  side: StickSide,
  report: CalibrationReport,
): Profile {
  const target = side === "left" ? profile.left_stick : profile.right_stick;
  const hasRange = report.circularity.sectors_visited >= 12;
  const updatedStick = {
    ...target,
    center_x: Number(report.rest.cx.toFixed(4)),
    center_y: Number(report.rest.cy.toFixed(4)),
    min_x: hasRange ? Number(Math.min(-0.5, report.circularity.min_x).toFixed(4)) : target.min_x,
    max_x: hasRange ? Number(Math.max(0.5, report.circularity.max_x).toFixed(4)) : target.max_x,
    min_y: hasRange ? Number(Math.min(-0.5, report.circularity.min_y).toFixed(4)) : target.min_y,
    max_y: hasRange ? Number(Math.max(0.5, report.circularity.max_y).toFixed(4)) : target.max_y,
    deadzone_mode: report.diagnosis.suggested_mode,
    deadzone_x: Number(report.diagnosis.recommended_dz_x.toFixed(4)),
    deadzone_y: Number(report.diagnosis.recommended_dz_y.toFixed(4)),
  };
  return side === "left"
    ? { ...profile, left_stick: updatedStick }
    : { ...profile, right_stick: updatedStick };
}
