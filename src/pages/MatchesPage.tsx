import { useTranslation } from "react-i18next";
import { Swords } from "lucide-react";

export function MatchesPage() {
  const { t } = useTranslation();

  return (
    <section className="rounded-xl border border-hairline bg-surface/70 p-6">
      <h2 className="flex items-center gap-2 text-sm font-semibold text-text-primary">
        <Swords className="h-4 w-4 text-accent-trick" />
        {t("matches.title")}
      </h2>
      <p className="mt-1 text-xs text-text-secondary">{t("matches.subtitle")}</p>
      <p className="mt-4 rounded-lg border border-dashed border-hairline bg-card-bar/40 p-4 text-xs leading-relaxed text-text-secondary">
        {t("matches.body")}
      </p>
    </section>
  );
}
