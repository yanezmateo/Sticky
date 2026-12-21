import { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, MotionConfig, motion, useReducedMotion } from "framer-motion";
import {
  Battery,
  BatteryCharging,
  GraduationCap,
  Moon,
  Power,
  Sparkles,
  Sun,
  X,
} from "lucide-react";
import { DriverBanner } from "./components/DriverBanner";
import { ModePickerModal } from "./components/ModePickerModal";
import { OnboardingTour } from "./components/OnboardingTour";
import { Sidebar, type NavSection } from "./components/Sidebar";
import { useDrivers } from "./hooks/useDrivers";
import { useProfiles } from "./hooks/useProfiles";
import { useTelemetry } from "./hooks/useTelemetry";
import { I18nProvider, useI18n } from "./i18n";
import { BindsMacrosPage } from "./pages/BindsMacrosPage";
import { CalibrationPage, applyReportToProfile } from "./pages/CalibrationPage";
import { DashboardPage } from "./pages/DashboardPage";
import { ProfilesSettingsPage } from "./pages/ProfilesSettingsPage";
import { SticksTriggersPage } from "./pages/SticksTriggersPage";
import type { CalibrationReport, StickSide, UiMode } from "./types/protocol";

function StickyShell() {
  const { t, setLang } = useI18n();
  const reduced = useReducedMotion();
  const [section, setSection] = useState<NavSection>("dashboard");
  const [modePickerOpen, setModePickerOpen] = useState(false);
  const [tourOpen, setTourOpen] = useState(false);
  const [tourHintVisible, setTourHintVisible] = useState(false);
  const autoTourCheckedRef = useRef(false);
  const tourHintTimerRef = useRef<number | null>(null);

  const { telemetryRef, status, setCorrectionEnabled, setDemoMode } = useTelemetry();
  const {
    profiles,
    activeProfile,
    settings,
    resolvedTheme,
    loading: profilesLoading,
    updateActiveProfile,
    saveProfileNow,
    selectProfile,
    createProfile,
    duplicateProfile,
    deleteProfile,
    setDefaultProfile,
    setOutputMode,
    setLedColor,
    testVibration,
    updateSettings,
  } = useProfiles();
  const {
    status: driverStatus,
    checking: driverChecking,
    busy: driverBusy,
    installing: driverInstalling,
    installProgress: driverInstallProgress,
    installSuccessMsg: driverInstallSuccessMsg,
    rebootRecommended: driverRebootRecommended,
    error: driverError,
    checkDrivers,
    installDrivers,
    openExternalUrl,
    setCloaking,
    emergencyUnhide,
    dismissInstallMessage,
  } = useDrivers();

  // Sync persisted language into I18nProvider
  useEffect(() => {
    setLang(settings.language);
  }, [setLang, settings.language]);

  // Open mode picker once on first launch after settings have loaded
  useEffect(() => {
    if (profilesLoading || autoTourCheckedRef.current) return;
    autoTourCheckedRef.current = true;
    if (!settings.onboarding_completed) {
      setSection("dashboard");
      setModePickerOpen(true);
    }
  }, [profilesLoading, settings.onboarding_completed]);

  // Keep active section valid when switching to Simple mode
  useEffect(() => {
    if (settings.ui_mode === "simple" && (section === "sticks" || section === "binds")) {
      setSection("dashboard");
    }
  }, [section, settings.ui_mode]);

  const handleSelectInitialMode = useCallback(
    (mode: UiMode, startTour: boolean) => {
      setModePickerOpen(false);
      setSection("dashboard");
      if (startTour) {
        void updateSettings({ ui_mode: mode });
        setTourOpen(true);
      } else {
        void updateSettings({ ui_mode: mode, onboarding_completed: true });
        setTourHintVisible(true);
        if (tourHintTimerRef.current !== null) {
          window.clearTimeout(tourHintTimerRef.current);
        }
        tourHintTimerRef.current = window.setTimeout(() => {
          setTourHintVisible(false);
          tourHintTimerRef.current = null;
        }, 7000);
      }
    },
    [updateSettings],
  );

  useEffect(() => {
    return () => {
      if (tourHintTimerRef.current !== null) {
        window.clearTimeout(tourHintTimerRef.current);
      }
    };
  }, []);

  const handleTourComplete = useCallback(
    (skipped: boolean) => {
      setTourOpen(false);
      if (!skipped) {
        setSection("dashboard");
      }
      if (!settings.onboarding_completed) {
        void updateSettings({ onboarding_completed: true });
      }
      if (skipped) {
        setTourHintVisible(true);
        if (tourHintTimerRef.current !== null) {
          window.clearTimeout(tourHintTimerRef.current);
        }
        tourHintTimerRef.current = window.setTimeout(() => {
          setTourHintVisible(false);
          tourHintTimerRef.current = null;
        }, 7000);
      }
    },
    [settings.onboarding_completed, updateSettings],
  );

  const handleRestartTutorial = useCallback(() => {
    setTourHintVisible(false);
    setSection("dashboard");
    setTourOpen(true);
  }, []);

  const hasSignal = status.connected || status.demo_mode;
  const BatteryIcon = status.charge_status === "charging" ? BatteryCharging : Battery;

  const handleApplyCalibrationToActive = async (side: StickSide, report: CalibrationReport) => {
    const updated = applyReportToProfile(activeProfile, side, report);
    await saveProfileNow(updated);
  };

  const handleApplyCalibrationToAll = async (side: StickSide, report: CalibrationReport) => {
    for (const p of profiles) {
      await saveProfileNow(applyReportToProfile(p, side, report));
    }
  };

  const toggleTheme = () => {
    void updateSettings({ theme: resolvedTheme === "dark" ? "light" : "dark" });
  };

  return (
    <div className="flex h-full w-full overflow-hidden bg-slate-50 text-slate-900 transition-colors duration-200 dark:bg-zinc-950 dark:text-zinc-100">
      <Sidebar
        active={section}
        uiMode={settings.ui_mode}
        onSelect={setSection}
        connected={status.connected}
        demoMode={status.demo_mode}
        outputMode={activeProfile.output_mode}
        virtualPadActive={status.virtual_pad_active}
      />

      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        {/* Compact Topbar */}
        <header data-tour="topbar-controls" className="flex h-14 shrink-0 items-center justify-between gap-3 border-b border-slate-200 bg-white/90 px-5 backdrop-blur-xs transition-colors duration-200 dark:border-zinc-800/90 dark:bg-zinc-900/80">
          <div className="flex min-w-0 items-center gap-2.5 text-xs">
            <span
              className={`inline-flex shrink-0 items-center gap-1.5 rounded-full border px-2.5 py-1 font-medium ${
                status.connected
                  ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-700 dark:text-emerald-400"
                  : status.demo_mode
                    ? "border-amber-500/35 bg-amber-500/15 text-amber-700 dark:text-amber-300"
                    : "border-slate-300 bg-slate-100 text-slate-600 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-400"
              }`}
            >
              <span
                className={`h-1.5 w-1.5 rounded-full ${
                  status.connected
                    ? "bg-emerald-500"
                    : status.demo_mode
                      ? "bg-amber-400 animate-pulse"
                      : "bg-slate-400 dark:bg-zinc-500"
                }`}
              />
              {status.demo_mode
                ? t("topbar.demo")
                : status.connected
                  ? `${status.transport === "usb" ? t("topbar.usb") : t("topbar.bt")}${
                      status.is_edge ? ` · ${t("topbar.edge")}` : ""
                    }`
                  : t("topbar.disconnected")}
            </span>

            {hasSignal && (
              <>
                <span className="hidden items-center gap-1 font-mono text-slate-600 sm:inline-flex dark:text-zinc-300">
                  <BatteryIcon className="h-3.5 w-3.5 text-emerald-600 dark:text-emerald-400" />
                  {status.battery_percent}%
                </span>
                <span className="hidden rounded-md bg-slate-100 px-2 py-0.5 font-mono text-[11px] font-semibold text-slate-700 md:inline-block dark:bg-zinc-800 dark:text-zinc-200">
                  {status.polling_hz} Hz
                </span>
              </>
            )}

            {settings.ui_mode === "advanced" && (
              <select
                aria-label={t("topbar.profile")}
                value={activeProfile.id}
                onChange={(e) => void selectProfile(e.target.value)}
                className="max-w-[160px] cursor-pointer truncate rounded-lg border border-slate-200 bg-slate-50 px-2 py-1 text-xs font-medium text-slate-800 outline-none focus:border-cyan-500 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
              >
                {profiles.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                  </option>
                ))}
              </select>
            )}
          </div>

          <div className="flex shrink-0 items-center gap-2">
            {(!status.connected || status.demo_mode) && (
              <button
                type="button"
                onClick={() => void setDemoMode(!status.demo_mode)}
                className={`inline-flex cursor-pointer items-center gap-1 rounded-xl border px-2.5 py-1.5 text-xs font-medium transition-all active:scale-[0.98] ${
                  status.demo_mode
                    ? "border-amber-500/40 bg-amber-500/15 text-amber-700 dark:text-amber-300"
                    : "border-slate-200 bg-slate-50 text-slate-700 hover:border-cyan-500/40 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-200"
                }`}
              >
                <Sparkles className="h-3.5 w-3.5" />
                <span className="hidden sm:inline">
                  {status.demo_mode ? t("topbar.stopDemo") : t("topbar.tryDemo")}
                </span>
              </button>
            )}

            <button
              type="button"
              onClick={toggleTheme}
              title={t("topbar.toggleTheme")}
              className="cursor-pointer rounded-xl border border-slate-200 bg-slate-50 p-2 text-slate-600 transition-colors hover:border-cyan-500/40 hover:text-slate-900 active:scale-[0.96] dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300 dark:hover:text-white"
            >
              {resolvedTheme === "dark" ? (
                <Sun className="h-4 w-4" />
              ) : (
                <Moon className="h-4 w-4" />
              )}
            </button>

            <button
              type="button"
              onClick={() => void setCorrectionEnabled(!status.correction_enabled)}
              className={`inline-flex cursor-pointer items-center gap-1.5 rounded-xl border px-3 py-1.5 text-xs font-semibold transition-all active:scale-[0.98] ${
                status.correction_enabled
                  ? "border-cyan-500/40 bg-cyan-600 text-white shadow-sm hover:bg-cyan-500 dark:bg-cyan-500 dark:text-zinc-950"
                  : "border-slate-300 bg-slate-200 text-slate-700 hover:bg-slate-300 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300"
              }`}
            >
              <Power className="h-3.5 w-3.5" />
              <span className="hidden sm:inline">
                {status.correction_enabled ? t("topbar.masterOn") : t("topbar.masterOff")}
              </span>
            </button>
          </div>
        </header>

        {/* Main Scrollable Content */}
        <main className="flex-1 overflow-y-auto px-5 py-5">
          <div className="mx-auto max-w-6xl space-y-4">
            <DriverBanner
              status={driverStatus}
              checking={driverChecking}
              installing={driverInstalling}
              installProgress={driverInstallProgress}
              installSuccessMsg={driverInstallSuccessMsg}
              rebootRecommended={driverRebootRecommended}
              installError={driverError}
              onRecheck={() => void checkDrivers()}
              onInstall={(target) => void installDrivers(target)}
              onOpenExternal={(url) => void openExternalUrl(url)}
              onDismissMessage={dismissInstallMessage}
              onEmergencyUnhide={() => void emergencyUnhide()}
            />

            {status.active_error && (
              <div className="rounded-xl border border-rose-500/35 bg-rose-500/10 px-4 py-2 text-xs font-medium text-rose-700 dark:text-rose-300">
                {status.active_error}
              </div>
            )}

            <AnimatePresence mode="wait">
              <motion.div
                key={section}
                initial={reduced ? false : { opacity: 0, y: 8 }}
                animate={{ opacity: 1, y: 0 }}
                exit={reduced ? undefined : { opacity: 0, y: -6 }}
                transition={{ duration: reduced ? 0 : 0.17, ease: "easeOut" }}
              >
                {section === "dashboard" && (
                  <DashboardPage
                    telemetryRef={telemetryRef}
                    status={status}
                    profile={activeProfile}
                    drivers={driverStatus}
                    theme={resolvedTheme}
                    simpleMode={settings.ui_mode === "simple"}
                    onToggleDemo={(en) => void setDemoMode(en)}
                    onGoToCalibration={() => setSection("calibration")}
                  />
                )}
                {section === "calibration" && (
                  <CalibrationPage
                    telemetryRef={telemetryRef}
                    hasSignal={hasSignal}
                    theme={resolvedTheme}
                    onApplyToActive={handleApplyCalibrationToActive}
                    onApplyToAll={handleApplyCalibrationToAll}
                    onToggleDemo={(en) => void setDemoMode(en)}
                  />
                )}
                {section === "sticks" && (
                  <SticksTriggersPage
                    telemetryRef={telemetryRef}
                    profile={activeProfile}
                    theme={resolvedTheme}
                    onUpdateProfile={updateActiveProfile}
                  />
                )}
                {section === "binds" && (
                  <BindsMacrosPage
                    telemetryRef={telemetryRef}
                    profile={activeProfile}
                    onUpdateProfile={updateActiveProfile}
                  />
                )}
                {section === "profiles" && (
                  <ProfilesSettingsPage
                    profiles={profiles}
                    activeProfile={activeProfile}
                    settings={settings}
                    simpleMode={settings.ui_mode === "simple"}
                    drivers={driverStatus}
                    driverBusy={driverBusy}
                    driverInstalling={driverInstalling}
                    driverError={driverError}
                    onSelectProfile={selectProfile}
                    onCreateProfile={createProfile}
                    onDuplicateProfile={duplicateProfile}
                    onDeleteProfile={deleteProfile}
                    onSetDefaultProfile={setDefaultProfile}
                    onUpdateProfile={updateActiveProfile}
                    onSetOutputMode={setOutputMode}
                    onSetLedColor={setLedColor}
                    onTestVibration={testVibration}
                    onUpdateSettings={updateSettings}
                    onSetCloaking={setCloaking}
                    onEmergencyUnhide={emergencyUnhide}
                    onInstallDrivers={installDrivers}
                    onCheckDrivers={checkDrivers}
                    onRestartTutorial={handleRestartTutorial}
                  />
                )}
              </motion.div>
            </AnimatePresence>
          </div>
        </main>
      </div>

      <ModePickerModal open={modePickerOpen} onSelectMode={handleSelectInitialMode} />

      <OnboardingTour
        open={tourOpen}
        uiMode={settings.ui_mode}
        activeSection={section}
        onNavigate={setSection}
        onComplete={handleTourComplete}
      />

      {tourHintVisible && !tourOpen && (
        <div className="fixed right-5 bottom-5 z-40 flex max-w-sm items-start gap-2.5 rounded-2xl border border-cyan-500/35 bg-white px-4 py-3 text-xs text-slate-700 shadow-xl dark:border-cyan-400/30 dark:bg-zinc-900 dark:text-zinc-200">
          <GraduationCap className="mt-0.5 h-4 w-4 shrink-0 text-cyan-600 dark:text-cyan-400" />
          <p className="leading-relaxed">{t("tour.skippedToast")}</p>
          <button
            type="button"
            aria-label={t("drivers.dismiss")}
            onClick={() => setTourHintVisible(false)}
            className="cursor-pointer rounded-md p-0.5 text-slate-400 hover:text-slate-700 dark:hover:text-zinc-100"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}
    </div>
  );
}

function getInitialLang(): "es" | "en" {
  try {
    return window.localStorage.getItem("sticky.lang") === "en" ? "en" : "es";
  } catch {
    return "es";
  }
}

export default function App() {
  return (
    <MotionConfig reducedMotion="user">
      <I18nProvider initialLang={getInitialLang()}>
        <StickyShell />
      </I18nProvider>
    </MotionConfig>
  );
}
