import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { ArrowLeft, ArrowRight, GraduationCap, X } from "lucide-react";
import { useI18n } from "../i18n";
import type { UiMode } from "../types/protocol";
import type { NavSection } from "./Sidebar";

interface TourStep {
  id: string;
  section: NavSection;
  target: string | null;
  titleKey: string;
  descKey: string;
}

const SIMPLE_TOUR_STEPS: readonly TourStep[] = [
  {
    id: "welcome-simple",
    section: "dashboard",
    target: null,
    titleKey: "tour.simpleS1Title",
    descKey: "tour.simpleS1Desc",
  },
  {
    id: "topbar",
    section: "dashboard",
    target: "topbar-controls",
    titleKey: "tour.s2Title",
    descKey: "tour.s2Desc",
  },
  {
    id: "dashboard",
    section: "dashboard",
    target: "dashboard-visualizers",
    titleKey: "tour.s3Title",
    descKey: "tour.s3Desc",
  },
  {
    id: "calibration",
    section: "calibration",
    target: "calibration-card",
    titleKey: "tour.s4Title",
    descKey: "tour.s4Desc",
  },
  {
    id: "ui-mode",
    section: "profiles",
    target: "ui-mode-section",
    titleKey: "tour.simpleS5Title",
    descKey: "tour.simpleS5Desc",
  },
];

const ADVANCED_TOUR_STEPS: readonly TourStep[] = [
  {
    id: "welcome",
    section: "dashboard",
    target: null,
    titleKey: "tour.s1Title",
    descKey: "tour.s1Desc",
  },
  {
    id: "topbar",
    section: "dashboard",
    target: "topbar-controls",
    titleKey: "tour.s2Title",
    descKey: "tour.s2Desc",
  },
  {
    id: "dashboard",
    section: "dashboard",
    target: "dashboard-visualizers",
    titleKey: "tour.s3Title",
    descKey: "tour.s3Desc",
  },
  {
    id: "calibration",
    section: "calibration",
    target: "calibration-card",
    titleKey: "tour.s4Title",
    descKey: "tour.s4Desc",
  },
  {
    id: "sticks",
    section: "sticks",
    target: "sticks-controls",
    titleKey: "tour.s5Title",
    descKey: "tour.s5Desc",
  },
  {
    id: "binds",
    section: "binds",
    target: "binds-controls",
    titleKey: "tour.s6Title",
    descKey: "tour.s6Desc",
  },
  {
    id: "profiles",
    section: "profiles",
    target: "profiles-section",
    titleKey: "tour.s7Title",
    descKey: "tour.s7Desc",
  },
  {
    id: "drivers",
    section: "profiles",
    target: "drivers-section",
    titleKey: "tour.s8Title",
    descKey: "tour.s8Desc",
  },
  {
    id: "restart",
    section: "profiles",
    target: "restart-tutorial-btn",
    titleKey: "tour.s9Title",
    descKey: "tour.s9Desc",
  },
];

interface Rect {
  top: number;
  left: number;
  width: number;
  height: number;
}

interface OnboardingTourProps {
  open: boolean;
  uiMode: UiMode;
  activeSection: NavSection;
  onNavigate: (section: NavSection) => void;
  onComplete: (skipped: boolean) => void;
}

const PAD = 6;
const MARGIN = 16;
const CARD_MAX_W = 370;

function clampRectToVisibleContainer(el: HTMLElement): Rect | null {
  const r = el.getBoundingClientRect();
  if (r.width <= 0 || r.height <= 0) return null;

  let minLeft = 8;
  let minTop = 8;
  let maxRight = window.innerWidth - 8;
  let maxBottom = window.innerHeight - 8;

  const main = el.closest("main");
  if (main) {
    const mr = main.getBoundingClientRect();
    minLeft = Math.max(minLeft, mr.left + 4);
    minTop = Math.max(minTop, mr.top + 4);
    maxRight = Math.min(maxRight, mr.right - 4);
    maxBottom = Math.min(maxBottom, mr.bottom - 4);
  }

  const left = Math.max(minLeft, r.left);
  const top = Math.max(minTop, r.top);
  const right = Math.min(maxRight, r.right);
  const bottom = Math.min(maxBottom, r.bottom);

  const width = right - left;
  const height = bottom - top;
  if (width <= 12 || height <= 12) return null;

  return { top, left, width, height };
}

function computePopoverStyle(rect: Rect | null, cardH: number): React.CSSProperties {
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const w = Math.min(CARD_MAX_W, vw - MARGIN * 2);
  const h = Math.max(180, Math.min(cardH || 240, vh - MARGIN * 2));

  if (!rect) {
    return {
      width: w,
      left: Math.max(MARGIN, Math.round((vw - w) / 2)),
      top: Math.max(MARGIN, Math.round((vh - h) / 2)),
    };
  }

  const boxTop = Math.max(8, rect.top - PAD);
  const boxLeft = Math.max(8, rect.left - PAD);
  const boxBottom = Math.min(vh - 8, rect.top + rect.height + PAD);
  const boxRight = Math.min(vw - 8, rect.left + rect.width + PAD);

  const spaceBelow = vh - boxBottom - MARGIN;
  const spaceAbove = boxTop - MARGIN;
  const spaceRight = vw - boxRight - MARGIN;
  const spaceLeft = boxLeft - MARGIN;

  let left = boxLeft + (boxRight - boxLeft) / 2 - w / 2;
  let top = boxBottom + 12;

  if (spaceBelow >= h + 12) {
    top = boxBottom + 12;
  } else if (spaceAbove >= h + 12) {
    top = boxTop - 12 - h;
  } else if (spaceRight >= w + 14) {
    left = boxRight + 14;
    top = boxTop + (boxBottom - boxTop) / 2 - h / 2;
  } else if (spaceLeft >= w + 14) {
    left = boxLeft - 14 - w;
    top = boxTop + (boxBottom - boxTop) / 2 - h / 2;
  } else {
    // Spotlight covers most of viewport: anchor neatly at bottom-right inside margins.
    left = vw - w - 20;
    top = vh - h - 20;
  }

  left = Math.max(MARGIN, Math.min(vw - w - MARGIN, left));
  top = Math.max(MARGIN, Math.min(vh - h - MARGIN, top));

  return { width: w, left: Math.round(left), top: Math.round(top) };
}

export function OnboardingTour({
  open,
  uiMode,
  activeSection,
  onNavigate,
  onComplete,
}: OnboardingTourProps) {
  const { t } = useI18n();
  const steps = uiMode === "simple" ? SIMPLE_TOUR_STEPS : ADVANCED_TOUR_STEPS;
  const [stepIdx, setStepIdx] = useState(0);
  const [targetRect, setTargetRect] = useState<Rect | null>(null);
  const [cardH, setCardH] = useState(240);
  const cardRef = useRef<HTMLDivElement>(null);
  const prevOpenRef = useRef(false);

  const safeIdx = Math.min(stepIdx, steps.length - 1);
  const step = steps[safeIdx] ?? steps[0];
  const isFirst = safeIdx === 0;
  const isLast = safeIdx === steps.length - 1;

  // Reset to step 0 when tour opens or mode changes
  useEffect(() => {
    if (open && !prevOpenRef.current) {
      setStepIdx(0);
      setTargetRect(null);
    }
    prevOpenRef.current = open;
  }, [open, uiMode]);

  // Navigate to the step's section when needed
  useEffect(() => {
    if (!open) return;
    if (activeSection !== step.section) {
      setTargetRect(null);
      onNavigate(step.section);
    }
  }, [activeSection, onNavigate, open, step.section]);

  const measureTarget = useCallback(
    (scrollIntoView: boolean) => {
      if (!open || !step.target) {
        setTargetRect(null);
        return;
      }
      const el = document.querySelector(`[data-tour="${step.target}"]`) as HTMLElement | null;
      if (!el) {
        setTargetRect(null);
        return;
      }
      if (scrollIntoView) {
        const rawH = el.getBoundingClientRect().height;
        el.scrollIntoView({
          behavior: "smooth",
          block: rawH > window.innerHeight * 0.65 ? "start" : "center",
          inline: "nearest",
        });
      }
      setTargetRect(clampRectToVisibleContainer(el));
    },
    [open, step.target],
  );

  // Re-measure after section switches / AnimatePresence transitions and on resize/scroll
  useEffect(() => {
    if (!open) return;
    if (!step.target) {
      setTargetRect(null);
      return;
    }

    let cancelled = false;
    const t1 = window.setTimeout(() => {
      if (!cancelled) measureTarget(true);
    }, 60);
    const t2 = window.setTimeout(() => {
      if (!cancelled) measureTarget(true);
    }, 260);
    const t3 = window.setTimeout(() => {
      if (!cancelled) measureTarget(false);
    }, 540);

    const onResizeOrScroll = () => measureTarget(false);
    window.addEventListener("resize", onResizeOrScroll);
    window.addEventListener("scroll", onResizeOrScroll, true);

    return () => {
      cancelled = true;
      window.clearTimeout(t1);
      window.clearTimeout(t2);
      window.clearTimeout(t3);
      window.removeEventListener("resize", onResizeOrScroll);
      window.removeEventListener("scroll", onResizeOrScroll, true);
    };
  }, [activeSection, measureTarget, open, step.target]);

  useLayoutEffect(() => {
    if (!open || !cardRef.current) return;
    const h = cardRef.current.getBoundingClientRect().height;
    if (h > 0 && Math.abs(h - cardH) > 4) {
      setCardH(h);
    }
  });

  const handleNext = useCallback(() => {
    if (isLast) {
      onComplete(false);
    } else {
      setStepIdx((i) => Math.min(steps.length - 1, i + 1));
    }
  }, [isLast, onComplete, steps.length]);

  const handlePrev = useCallback(() => {
    if (!isFirst) {
      setStepIdx((i) => Math.max(0, i - 1));
    }
  }, [isFirst]);

  // Keyboard shortcuts
  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onComplete(true);
      } else if (e.key === "ArrowRight" || e.key === "Enter") {
        e.preventDefault();
        handleNext();
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        handlePrev();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleNext, handlePrev, onComplete, open]);

  if (!open) return null;

  const stepLabel = t("tour.stepOf")
    .replace("{current}", String(safeIdx + 1))
    .replace("{total}", String(steps.length));

  const popoverStyle = computePopoverStyle(targetRect, cardH);

  const spotTop = targetRect ? Math.max(4, targetRect.top - PAD) : 0;
  const spotLeft = targetRect ? Math.max(4, targetRect.left - PAD) : 0;
  const spotWidth = targetRect
    ? Math.max(0, Math.min(window.innerWidth - spotLeft - 4, targetRect.width + PAD * 2))
    : 0;
  const spotHeight = targetRect
    ? Math.max(0, Math.min(window.innerHeight - spotTop - 4, targetRect.height + PAD * 2))
    : 0;

  return (
    <div
      className="fixed inset-0 z-50 overflow-hidden"
      role="dialog"
      aria-modal="true"
      aria-label={t(step.titleKey)}
    >
      {/* Clickable translucent blocker */}
      <div
        className={`fixed inset-0 ${targetRect && spotWidth > 0 && spotHeight > 0 ? "bg-transparent" : "bg-zinc-950/72 backdrop-blur-[2px]"}`}
        onClick={(e) => e.stopPropagation()}
      />

      {/* Spotlight cutout clamped strictly inside viewport/main */}
      {targetRect && spotWidth > 0 && spotHeight > 0 && (
        <div
          className="pointer-events-none fixed rounded-2xl border-2 border-cyan-400 transition-all duration-200 ease-out"
          style={{
            top: spotTop,
            left: spotLeft,
            width: spotWidth,
            height: spotHeight,
            boxShadow: "0 0 0 9999px rgba(9, 9, 11, 0.72), 0 0 24px rgba(34, 211, 238, 0.45)",
          }}
        />
      )}

      {/* Explanation Card */}
      <div
        ref={cardRef}
        style={popoverStyle}
        className="fixed z-10 max-h-[calc(100vh-32px)] overflow-y-auto rounded-2xl border border-cyan-500/40 bg-white p-5 text-slate-900 shadow-2xl transition-all duration-200 ease-out dark:border-cyan-400/35 dark:bg-zinc-900 dark:text-zinc-100"
      >
        <div className="mb-3 flex items-center justify-between gap-2">
          <span className="inline-flex items-center gap-1.5 rounded-full bg-cyan-500/12 px-2.5 py-0.5 text-[11px] font-semibold text-cyan-700 dark:text-cyan-300">
            <GraduationCap className="h-3.5 w-3.5" />
            {stepLabel}
          </span>
          <button
            type="button"
            onClick={() => onComplete(true)}
            aria-label={t("tour.skip")}
            className="cursor-pointer rounded-lg p-1 text-slate-400 transition-colors hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-zinc-800 dark:hover:text-zinc-200"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <h3 className="text-base font-bold tracking-tight text-slate-900 dark:text-zinc-100">
          {t(step.titleKey)}
        </h3>
        <p className="mt-1.5 text-xs leading-relaxed text-slate-600 dark:text-zinc-300">
          {t(step.descKey)}
        </p>

        {/* Progress dots */}
        <div className="mt-4 flex items-center gap-1.5">
          {steps.map((s, idx) => (
            <button
              key={s.id}
              type="button"
              aria-label={`${idx + 1}`}
              onClick={() => setStepIdx(idx)}
              className={`h-1.5 cursor-pointer rounded-full transition-all ${
                idx === safeIdx
                  ? "w-5 bg-cyan-500 dark:bg-cyan-400"
                  : idx < safeIdx
                    ? "w-2 bg-cyan-500/45"
                    : "w-2 bg-slate-300 dark:bg-zinc-700"
              }`}
            />
          ))}
        </div>

        {isFirst && (
          <p className="mt-3 rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-[11px] text-slate-500 dark:border-zinc-800 dark:bg-zinc-950/70 dark:text-zinc-400">
            {t("tour.reopenHint")}
          </p>
        )}

        <div className="mt-4 flex items-center justify-between gap-2 pt-1">
          <button
            type="button"
            onClick={() => onComplete(true)}
            className="cursor-pointer rounded-lg px-2 py-1.5 text-xs font-medium text-slate-500 transition-colors hover:bg-slate-100 hover:text-slate-800 dark:text-zinc-400 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
          >
            {t("tour.skip")}
          </button>

          <div className="flex items-center gap-2">
            {!isFirst && (
              <button
                type="button"
                onClick={handlePrev}
                className="inline-flex cursor-pointer items-center gap-1 rounded-xl border border-slate-300 bg-white px-3 py-1.5 text-xs font-medium text-slate-700 transition-colors hover:bg-slate-50 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-200 dark:hover:bg-zinc-700"
              >
                <ArrowLeft className="h-3.5 w-3.5" />
                {t("tour.prev")}
              </button>
            )}
            <button
              type="button"
              onClick={handleNext}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl bg-cyan-600 px-3.5 py-1.5 text-xs font-semibold text-white shadow-sm transition-colors hover:bg-cyan-500 active:scale-[0.98] dark:bg-cyan-500 dark:text-zinc-950"
            >
              {isLast ? t("tour.finish") : t("tour.next")}
              {!isLast && <ArrowRight className="h-3.5 w-3.5" />}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
