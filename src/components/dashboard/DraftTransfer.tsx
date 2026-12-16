import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import type { HistorySession } from "@/lib/tauri";

export function DraftTransfer({incoming, source, busy, active, dirty, accept, consume}: {
  incoming?: HistorySession | null;
  source: HistorySession | null;
  busy: boolean;
  active: boolean;
  dirty: boolean;
  accept: () => void;
  consume?: () => void;
}) {
  const {t} = useTranslation();
  useEffect(() => {
    if (incoming && active && !busy && !dirty) accept();
  }, [incoming, active, busy, dirty, accept]);
  return incoming ? <div role="alert" className="flex flex-wrap items-center gap-3 text-sm">
        {incoming.setCode} · {new Date(incoming.startedAt * 1000).toLocaleString()} · {t("trace.confirm")}
        <button className="rounded border border-hairline p-2 text-accent-trick" disabled={busy} onClick={accept}>{t("trace.replace")}</button>
        <button onClick={consume}>{t("trace.keep")}</button>
      </div> : source && <p className="text-sm text-accent-trick">
        {t("trace.final")} · {source.setCode} · {new Date(source.startedAt * 1000).toLocaleString()} · {source.pool.length}
      </p>;
}
