import { Database, Droplets, Eye, Languages, LogOut, Monitor } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { Locale } from "@/types/tracker";

export interface DashboardHeaderProps {
  locale: Locale;
  preferredArtLang: "zh" | "en";
  onToggleLocale: () => void;
  onToggleArtLanguage: () => void;
  onToggleOverlay: () => void | Promise<void>;
  openManaCapsule: boolean;
  onToggleManaCapsule: () => void;
  showOverlayOnStart: boolean;
  onToggleShowOnStart: () => void;
  onExit: () => void;
}

export function DashboardHeader({
  locale,
  preferredArtLang,
  onToggleLocale,
  onToggleArtLanguage,
  onToggleOverlay,
  openManaCapsule,
  onToggleManaCapsule,
  showOverlayOnStart,
  onToggleShowOnStart,
  onExit,
}: DashboardHeaderProps) {
  const { t } = useTranslation();

  return (
    <header className="border-b border-hairline bg-surface/90 backdrop-blur-md px-6 py-4">
      <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-4">
        <div className="flex items-center gap-3">
          <div className="flex h-9 w-9 items-center justify-center rounded-lg bg-accent-pro/15 text-accent-pro border border-accent-pro/30">
            <Database className="h-5 w-5" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h1 className="text-base font-semibold tracking-tight">
                {t("app.title")}
              </h1>
              <span className="rounded-full bg-accent-trick/15 px-2.5 py-0.5 text-xs font-medium text-accent-trick border border-accent-trick/30">
                {t("app.phaseBadge")}
              </span>
            </div>
            <p className="text-xs text-text-secondary">
              {t("app.guestNotice")}
            </p>
          </div>
        </div>

        <div className="flex items-center gap-3">
          <button
            type="button"
            onClick={onToggleLocale}
            className="flex items-center gap-1.5 rounded-lg border border-hairline bg-card-bar px-3 py-1.5 text-xs font-medium text-text-primary transition duration-180 ease-hdt-ease hover:border-white/20"
          >
            <Languages className="h-3.5 w-3.5 text-accent-trick" />
            <span>
              {t("app.language")}: {locale}
            </span>
          </button>

          <button
            type="button"
            onClick={onToggleArtLanguage}
            className="rounded-lg border border-hairline bg-card-bar px-3 py-1.5 text-xs font-medium text-text-primary transition duration-180 ease-hdt-ease hover:border-white/20"
          >
            {t("app.artLanguage")}: {preferredArtLang.toUpperCase()}
          </button>

          <button
            type="button"
            onClick={() => void onToggleOverlay()}
            className="flex items-center gap-1.5 rounded-lg border border-hairline bg-card-bar px-3 py-1.5 text-xs font-medium text-text-primary transition duration-180 ease-hdt-ease hover:border-accent-trick/50"
          >
            <Eye className="h-3.5 w-3.5 text-accent-trick" />
            <span>{t("app.toggleOverlay")}</span>
          </button>

          <button
            type="button"
            onClick={onToggleManaCapsule}
            title={t("overlay.openManaCapsuleToggle")}
            className={`flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium transition duration-180 ease-hdt-ease ${
              openManaCapsule
                ? "border-accent-trick/50 bg-accent-trick/10 text-accent-trick"
                : "border-hairline bg-card-bar text-text-primary hover:border-white/20"
            }`}
          >
            <Droplets className="h-3.5 w-3.5" />
            <span>{t("overlay.openManaCapsuleToggle")}</span>
          </button>

          <button
            type="button"
            onClick={onToggleShowOnStart}
            title={t("overlay.showOnStart")}
            className={`flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium transition duration-180 ease-hdt-ease ${
              showOverlayOnStart
                ? "border-accent-trick/50 bg-accent-trick/10 text-accent-trick"
                : "border-hairline bg-card-bar text-text-primary hover:border-white/20"
            }`}
          >
            <Monitor className="h-3.5 w-3.5" />
            <span>{t("overlay.showOnStart")}</span>
          </button>

          <button
            type="button"
            onClick={onExit}
            title={t("overlay.exitHint")}
            className="flex items-center gap-1.5 rounded-lg border border-red-500/40 bg-red-500/10 px-3 py-1.5 text-xs font-medium text-red-300 transition duration-180 ease-hdt-ease hover:bg-red-500/20"
          >
            <LogOut className="h-3.5 w-3.5" />
            <span>{t("overlay.exitApp")}</span>
          </button>
        </div>
      </div>
    </header>
  );
}
