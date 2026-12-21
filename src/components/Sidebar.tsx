import { motion, useReducedMotion } from "framer-motion";
import {
  Activity,
  Compass,
  FolderCog,
  Gamepad2,
  Keyboard,
  SlidersHorizontal,
} from "lucide-react";
import { useI18n } from "../i18n";
import type { OutputMode, UiMode } from "../types/protocol";

export type NavSection = "dashboard" | "calibration" | "sticks" | "binds" | "profiles";

interface SidebarProps {
  active: NavSection;
  uiMode: UiMode;
  onSelect: (section: NavSection) => void;
  connected: boolean;
  demoMode: boolean;
  outputMode: OutputMode;
  virtualPadActive: boolean;
}

const NAV_ITEMS: { id: NavSection; key: string; icon: typeof Activity }[] = [
  { id: "dashboard", key: "nav.dashboard", icon: Activity },
  { id: "calibration", key: "nav.calibration", icon: Compass },
  { id: "sticks", key: "nav.sticks", icon: SlidersHorizontal },
  { id: "binds", key: "nav.binds", icon: Keyboard },
  { id: "profiles", key: "nav.profiles", icon: FolderCog },
];

export function Sidebar({
  active,
  uiMode,
  onSelect,
  connected,
  demoMode,
  outputMode,
  virtualPadActive,
}: SidebarProps) {
  const { t } = useI18n();
  const reduced = useReducedMotion();
  const visibleItems =
    uiMode === "simple"
      ? NAV_ITEMS.filter(
          (item) => item.id === "dashboard" || item.id === "calibration" || item.id === "profiles",
        )
      : NAV_ITEMS;

  return (
    <aside className="flex h-full w-60 shrink-0 flex-col border-r border-slate-200 bg-white/95 px-3 py-4 transition-colors duration-200 dark:border-zinc-800/90 dark:bg-zinc-900/95">
      <div className="mb-6 flex items-center gap-2.5 px-2">
        <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-gradient-to-br from-cyan-500 to-sky-600 text-white shadow-sm dark:from-cyan-400 dark:to-sky-500 dark:text-zinc-950">
          <Gamepad2 className="h-5 w-5" />
        </div>
        <div className="min-w-0">
          <div className="truncate text-base font-bold tracking-tight text-slate-900 dark:text-zinc-100">
            {t("app.title")}
          </div>
          <div className="truncate text-[11px] font-medium text-slate-500 dark:text-zinc-400">
            DualSense Anti-Drift
          </div>
        </div>
      </div>

      <nav className="flex flex-1 flex-col gap-1">
        {visibleItems.map(({ id, key, icon: Icon }) => {
          const isActive = active === id;
          const labelKey = uiMode === "simple" && id === "profiles" ? "nav.settingsSimple" : key;
          return (
            <button
              key={id}
              type="button"
              data-tour={`nav-${id}`}
              onClick={() => onSelect(id)}
              className={`relative flex cursor-pointer items-center gap-2.5 rounded-xl px-3 py-2.5 text-left text-sm font-medium transition-colors duration-150 ${
                isActive
                  ? "text-cyan-700 dark:text-cyan-300"
                  : "text-slate-600 hover:bg-slate-100 hover:text-slate-900 dark:text-zinc-400 dark:hover:bg-zinc-800/70 dark:hover:text-zinc-100"
              }`}
            >
              {isActive && (
                <motion.span
                  layoutId="active-nav"
                  transition={
                    reduced
                      ? { duration: 0 }
                      : { type: "spring", stiffness: 420, damping: 34 }
                  }
                  className="absolute inset-0 rounded-xl border border-cyan-500/25 bg-cyan-500/10 dark:border-cyan-400/25 dark:bg-cyan-400/10"
                />
              )}
              <Icon className="relative z-10 h-4 w-4 shrink-0" />
              <span className="relative z-10 truncate">{t(labelKey)}</span>
            </button>
          );
        })}
      </nav>

      <div className="mt-4 rounded-xl border border-slate-200 bg-slate-50 p-3 text-xs dark:border-zinc-800 dark:bg-zinc-950/70">
        <div className="flex items-center justify-between">
          <span className="text-slate-500 dark:text-zinc-400">{t("dashboard.statConnection")}</span>
          <span
            className={`inline-flex items-center gap-1.5 font-semibold ${
              connected
                ? "text-emerald-600 dark:text-emerald-400"
                : demoMode
                  ? "text-amber-600 dark:text-amber-400"
                  : "text-slate-500 dark:text-zinc-500"
            }`}
          >
            <span
              className={`h-2 w-2 rounded-full ${
                connected
                  ? "bg-emerald-500"
                  : demoMode
                    ? "bg-amber-400 animate-pulse"
                    : "bg-slate-400 dark:bg-zinc-600"
              }`}
            />
            {connected ? "OK" : demoMode ? "Demo" : "Off"}
          </span>
        </div>
        <div className="mt-2 flex items-center justify-between border-t border-slate-200 pt-2 dark:border-zinc-800">
          <span className="text-slate-500 dark:text-zinc-400">{t("topbar.virtual")}</span>
          <span className="font-mono font-semibold text-slate-800 dark:text-zinc-200">
            {outputMode === "Xbox360" ? "X360" : "DS4"}
            {virtualPadActive ? " •" : ""}
          </span>
        </div>
      </div>
    </aside>
  );
}
