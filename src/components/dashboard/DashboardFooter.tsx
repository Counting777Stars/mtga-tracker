import { useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { isTauriRuntime } from "@/lib/tauri";
import { useTranslation } from "react-i18next";

export function DashboardFooter() {
  const { t } = useTranslation();

  const [version, setVersion] = useState("");
  useEffect(() => {
    if (isTauriRuntime()) void getVersion().then(setVersion).catch(() => undefined);
  }, []);
  return (
    <footer className="border-t border-hairline bg-surface/60 px-6 py-3 text-xs text-text-secondary">
      <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-2">
        <span>
          {t("attribution.prefix")} {t("attribution.seventeenLands")} ·{" "}
          {t("attribution.mtgch")}
        </span>
        {version && <span className="tabular-nums">v{version}</span>}
      </div>
    </footer>
  );
}
