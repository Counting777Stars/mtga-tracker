import { useTranslation } from "react-i18next";

export function DashboardFooter() {
  const { t } = useTranslation();

  return (
    <footer className="border-t border-hairline bg-surface/60 px-6 py-3 text-xs text-text-secondary">
      <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-2">
        <span>
          {t("attribution.prefix")} {t("attribution.seventeenLands")} ·{" "}
          {t("attribution.mtgch")}
        </span>
        <span className="tabular-nums">v0.1.0 · Phase 2</span>
      </div>
    </footer>
  );
}
