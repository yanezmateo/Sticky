import { useEffect, useRef, useState, type MutableRefObject } from "react";
import { useI18n } from "../i18n";
import {
  INPUT_BUTTONS,
  isButtonPressed,
  type InputButton,
  type ResolvedTheme,
  type TelemetryFrame,
} from "../types/protocol";

type DiagramStickMode = "corrected" | "raw" | "overlay";

interface DualSenseDiagramProps {
  telemetryRef: MutableRefObject<TelemetryFrame>;
  theme: ResolvedTheme;
  ledRgb: [number, number, number];
}

export function DualSenseDiagram({ telemetryRef, theme, ledRgb }: DualSenseDiagramProps) {
  const { t } = useI18n();
  const [stickMode, setStickMode] = useState<DiagramStickMode>("overlay");
  const modeRef = useRef<DiagramStickMode>(stickMode);
  modeRef.current = stickMode;
  const themeRef = useRef(theme);
  themeRef.current = theme;

  const btnRefs = useRef<Partial<Record<InputButton, SVGElement | null>>>({});
  const lStickRawRef = useRef<SVGCircleElement | null>(null);
  const lStickCorrRef = useRef<SVGCircleElement | null>(null);
  const rStickRawRef = useRef<SVGCircleElement | null>(null);
  const rStickCorrRef = useRef<SVGCircleElement | null>(null);
  const l2FillRef = useRef<SVGRectElement | null>(null);
  const r2FillRef = useRef<SVGRectElement | null>(null);

  useEffect(() => {
    let rafId = 0;
    const maxOff = 13;

    const tick = () => {
      const f = telemetryRef.current;
      const mode = modeRef.current;
      const isDark = themeRef.current === "dark";
      const activeFill = isDark ? "#22d3ee" : "#0891b2";
      const inactiveFill = isDark ? "#27272a" : "#e2e8f0";
      const activeStroke = isDark ? "#67e8f9" : "#0e7490";
      const inactiveStroke = isDark ? "#52525b" : "#94a3b8";

      const mask = f.raw_buttons;
      for (let i = 0; i < INPUT_BUTTONS.length; i++) {
        const b = INPUT_BUTTONS[i];
        const el = btnRefs.current[b];
        if (!el) continue;
        const pressed = isButtonPressed(mask, b);
        el.setAttribute("fill", pressed ? activeFill : inactiveFill);
        el.setAttribute("stroke", pressed ? activeStroke : inactiveStroke);
      }

      // Sticks (L: 162,158  R: 258,158)
      const showRaw = mode === "raw" || mode === "overlay";
      const showCorr = mode === "corrected" || mode === "overlay";

      if (lStickRawRef.current) {
        lStickRawRef.current.style.display = showRaw ? "block" : "none";
        lStickRawRef.current.setAttribute(
          "transform",
          `translate(${(f.raw_lx * maxOff).toFixed(2)}, ${(f.raw_ly * maxOff).toFixed(2)})`,
        );
      }
      if (lStickCorrRef.current) {
        lStickCorrRef.current.style.display = showCorr ? "block" : "none";
        lStickCorrRef.current.setAttribute(
          "transform",
          `translate(${(f.lx * maxOff).toFixed(2)}, ${(f.ly * maxOff).toFixed(2)})`,
        );
      }
      if (rStickRawRef.current) {
        rStickRawRef.current.style.display = showRaw ? "block" : "none";
        rStickRawRef.current.setAttribute(
          "transform",
          `translate(${(f.raw_rx * maxOff).toFixed(2)}, ${(f.raw_ry * maxOff).toFixed(2)})`,
        );
      }
      if (rStickCorrRef.current) {
        rStickCorrRef.current.style.display = showCorr ? "block" : "none";
        rStickCorrRef.current.setAttribute(
          "transform",
          `translate(${(f.rx * maxOff).toFixed(2)}, ${(f.ry * maxOff).toFixed(2)})`,
        );
      }

      // Trigger fill bars (width 0..56)
      if (l2FillRef.current) {
        l2FillRef.current.setAttribute("width", ((f.l2 / 255) * 56).toFixed(1));
      }
      if (r2FillRef.current) {
        r2FillRef.current.setAttribute("width", ((f.r2 / 255) * 56).toFixed(1));
      }

      rafId = requestAnimationFrame(tick);
    };

    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  }, [telemetryRef]);

  const setBtnRef = (btn: InputButton) => (el: SVGElement | null) => {
    btnRefs.current[btn] = el;
  };

  const lightbarCss = `rgb(${ledRgb[0]}, ${ledRgb[1]}, ${ledRgb[2]})`;
  const shellFill = theme === "dark" ? "#18181b" : "#f1f5f9";
  const shellStroke = theme === "dark" ? "#3f3f46" : "#94a3b8";
  const wellFill = theme === "dark" ? "#09090b" : "#ffffff";
  const textFill = theme === "dark" ? "#a1a1aa" : "#475569";

  return (
    <div className="flex flex-col rounded-2xl border border-slate-200 bg-white p-4 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
      <div className="mb-2 flex flex-wrap items-start justify-between gap-2">
        <div>
          <h3 className="text-sm font-semibold text-slate-900 dark:text-zinc-100">
            {t("dashboard.diagramTitle")}
          </h3>
          <p className="text-xs text-slate-500 dark:text-zinc-400">
            {t("dashboard.diagramSubtitle")}
          </p>
        </div>

        <div className="flex items-center gap-1 rounded-xl border border-slate-200 bg-slate-100 p-0.5 text-[11px] dark:border-zinc-800 dark:bg-zinc-950">
          {(["corrected", "raw", "overlay"] as DiagramStickMode[]).map((m) => (
            <button
              key={m}
              type="button"
              onClick={() => setStickMode(m)}
              className={`cursor-pointer rounded-lg px-2 py-1 font-medium transition-colors ${
                stickMode === m
                  ? "bg-white text-cyan-700 shadow-xs dark:bg-zinc-800 dark:text-cyan-400"
                  : "text-slate-600 hover:text-slate-900 dark:text-zinc-400 dark:hover:text-zinc-200"
              }`}
            >
              {m === "raw"
                ? t("stick.rawShort")
                : m === "corrected"
                  ? t("stick.correctedShort")
                  : t("stick.overlay")}
            </button>
          ))}
        </div>
      </div>

      <div className="flex flex-1 items-center justify-center py-1">
        <svg viewBox="0 0 420 265" className="h-auto w-full max-w-[440px]">
          {/* L2 / R2 analog bars */}
          <g>
            <rect x="66" y="10" width="56" height="10" rx="5" fill={wellFill} stroke={shellStroke} strokeWidth="1" />
            <rect ref={l2FillRef} x="66" y="10" width="0" height="10" rx="5" fill="#22d3ee" />
            <text x="58" y="19" textAnchor="end" fontSize="9" fill={textFill} fontWeight="600">L2</text>

            <rect x="298" y="10" width="56" height="10" rx="5" fill={wellFill} stroke={shellStroke} strokeWidth="1" />
            <rect ref={r2FillRef} x="298" y="10" width="0" height="10" rx="5" fill="#22d3ee" />
            <text x="362" y="19" textAnchor="start" fontSize="9" fill={textFill} fontWeight="600">R2</text>
          </g>

          {/* L1 / R1 bumpers */}
          <rect ref={setBtnRef("L1")} x="64" y="28" width="60" height="15" rx="6" strokeWidth="1.5" />
          <text x="94" y="39" textAnchor="middle" fontSize="9" fill={textFill} fontWeight="600" pointerEvents="none">L1</text>
          <rect ref={setBtnRef("R1")} x="296" y="28" width="60" height="15" rx="6" strokeWidth="1.5" />
          <text x="326" y="39" textAnchor="middle" fontSize="9" fill={textFill} fontWeight="600" pointerEvents="none">R1</text>

          {/* Controller body */}
          <path
            d="M 88 46 L 332 46 C 365 46, 386 78, 394 148 C 402 212, 382 246, 354 246 C 330 246, 314 214, 294 190 L 126 190 C 106 214, 90 246, 66 246 C 38 246, 18 212, 26 148 C 34 78, 55 46, 88 46 Z"
            fill={shellFill}
            stroke={shellStroke}
            strokeWidth="2"
          />

          {/* Touchpad */}
          <rect ref={setBtnRef("TouchpadClick")} x="148" y="52" width="124" height="58" rx="9" strokeWidth="1.5" />
          {/* Lightbar glow strips */}
          <line x1="150" y1="54" x2="150" y2="108" stroke={lightbarCss} strokeWidth="3.5" strokeLinecap="round" opacity="0.85" />
          <line x1="270" y1="54" x2="270" y2="108" stroke={lightbarCss} strokeWidth="3.5" strokeLinecap="round" opacity="0.85" />

          {/* Create / Options / PS / Mute */}
          <rect ref={setBtnRef("Create")} x="128" y="66" width="10" height="18" rx="5" strokeWidth="1.5" />
          <rect ref={setBtnRef("Options")} x="282" y="66" width="10" height="18" rx="5" strokeWidth="1.5" />
          <circle ref={setBtnRef("Ps")} cx="210" cy="144" r="10" strokeWidth="1.5" />
          <text x="210" y="147" textAnchor="middle" fontSize="7" fill={textFill} fontWeight="700" pointerEvents="none">PS</text>
          <rect ref={setBtnRef("Mute")} x="197" y="164" width="26" height="8" rx="4" strokeWidth="1.2" />

          {/* D-Pad */}
          <rect ref={setBtnRef("DpadUp")} x="86" y="78" width="20" height="22" rx="4" strokeWidth="1.5" />
          <rect ref={setBtnRef("DpadDown")} x="86" y="114" width="20" height="22" rx="4" strokeWidth="1.5" />
          <rect ref={setBtnRef("DpadLeft")} x="68" y="96" width="22" height="20" rx="4" strokeWidth="1.5" />
          <rect ref={setBtnRef("DpadRight")} x="102" y="96" width="22" height="20" rx="4" strokeWidth="1.5" />

          {/* Face buttons */}
          <circle ref={setBtnRef("Triangle")} cx="324" cy="84" r="11" strokeWidth="1.5" />
          <text x="324" y="88" textAnchor="middle" fontSize="11" fill={textFill} pointerEvents="none">△</text>
          <circle ref={setBtnRef("Cross")} cx="324" cy="130" r="11" strokeWidth="1.5" />
          <text x="324" y="134" textAnchor="middle" fontSize="12" fill={textFill} pointerEvents="none">×</text>
          <circle ref={setBtnRef("Square")} cx="301" cy="107" r="11" strokeWidth="1.5" />
          <text x="301" y="111" textAnchor="middle" fontSize="10" fill={textFill} pointerEvents="none">□</text>
          <circle ref={setBtnRef("Circle")} cx="347" cy="107" r="11" strokeWidth="1.5" />
          <text x="347" y="111" textAnchor="middle" fontSize="11" fill={textFill} pointerEvents="none">○</text>

          {/* Left Stick */}
          <circle cx="158" cy="158" r="24" fill={wellFill} stroke={shellStroke} strokeWidth="1.5" />
          <circle ref={setBtnRef("L3")} cx="158" cy="158" r="6" strokeWidth="1" opacity="0.4" />
          <circle ref={lStickRawRef} cx="158" cy="158" r="10" fill="rgba(251,113,133,0.28)" stroke="#fb7185" strokeWidth="2" />
          <circle ref={lStickCorrRef} cx="158" cy="158" r="11" fill="rgba(34,211,238,0.35)" stroke="#22d3ee" strokeWidth="2" />

          {/* Right Stick */}
          <circle cx="262" cy="158" r="24" fill={wellFill} stroke={shellStroke} strokeWidth="1.5" />
          <circle ref={setBtnRef("R3")} cx="262" cy="158" r="6" strokeWidth="1" opacity="0.4" />
          <circle ref={rStickRawRef} cx="262" cy="158" r="10" fill="rgba(251,113,133,0.28)" stroke="#fb7185" strokeWidth="2" />
          <circle ref={rStickCorrRef} cx="262" cy="158" r="11" fill="rgba(34,211,238,0.35)" stroke="#22d3ee" strokeWidth="2" />

          {/* DualSense Edge Fn & Paddles */}
          <g>
            <rect ref={setBtnRef("FnLeft")} x="142" y="196" width="32" height="12" rx="4" strokeWidth="1.3" />
            <text x="158" y="205" textAnchor="middle" fontSize="7.5" fill={textFill} fontWeight="600" pointerEvents="none">FnL</text>

            <rect ref={setBtnRef("FnRight")} x="246" y="196" width="32" height="12" rx="4" strokeWidth="1.3" />
            <text x="262" y="205" textAnchor="middle" fontSize="7.5" fill={textFill} fontWeight="600" pointerEvents="none">FnR</text>

            <rect ref={setBtnRef("PaddleLeft")} x="116" y="218" width="54" height="18" rx="6" strokeWidth="1.3" />
            <text x="143" y="230" textAnchor="middle" fontSize="8" fill={textFill} fontWeight="600" pointerEvents="none">Paddle L</text>

            <rect ref={setBtnRef("PaddleRight")} x="250" y="218" width="54" height="18" rx="6" strokeWidth="1.3" />
            <text x="277" y="230" textAnchor="middle" fontSize="8" fill={textFill} fontWeight="600" pointerEvents="none">Paddle R</text>

            <text x="210" y="230" textAnchor="middle" fontSize="8" fill={textFill} opacity="0.7">Edge</text>
          </g>
        </svg>
      </div>
    </div>
  );
}
