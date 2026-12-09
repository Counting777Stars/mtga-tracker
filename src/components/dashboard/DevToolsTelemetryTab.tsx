import { useTranslation } from "react-i18next";
import { Activity, ClipboardCopy, Download, Trash2 } from "lucide-react";
import type {
  DevtoolsEvent,
  DevtoolsEventCategory,
} from "@/lib/devtoolsTelemetry";

const EVENT_FILTERS: (DevtoolsEventCategory | "all")[] = [
  "all",
  "overlay",
  "ipc",
  "match",
  "error",
];

interface DevToolsTelemetryTabProps {
  events: DevtoolsEvent[];
  filter: DevtoolsEventCategory | "all";
  copied: boolean;
  onFilterChange: (filter: DevtoolsEventCategory | "all") => void;
  onClear: () => void;
  onCopy: () => void;
  onExport: () => void;
}

export function DevToolsTelemetryTab({
  events,
  filter,
  copied,
  onFilterChange,
  onClear,
  onCopy,
  onExport,
}: DevToolsTelemetryTabProps) {
  const { t } = useTranslation();
  const filteredEvents =
    filter === "all" ? events : events.filter((event) => event.category === filter);

  return (
    <section className="rounded-xl border border-hairline bg-surface/70 p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="flex items-center gap-2 text-sm font-semibold text-text-primary">
          <Activity className="h-4 w-4 text-accent-trick" />
          {t("devtools.telemetry.title")}
        </h3>
        <div className="flex flex-wrap items-center gap-1.5">
          {EVENT_FILTERS.map((item) => (
            <button
              key={item}
              type="button"
              onClick={() => onFilterChange(item)}
              className={`rounded-lg border px-2 py-0.5 text-[10px] ${
                filter === item
                  ? "border-accent-trick/40 bg-accent-trick/15 text-accent-trick"
                  : "border-hairline bg-card-bar text-text-secondary hover:text-text-primary"
              }`}
            >
              {t(`devtools.telemetry.filters.${item}`)}
            </button>
          ))}
          <button
            type="button"
            onClick={onClear}
            className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2 py-0.5 text-[10px] text-text-secondary hover:text-text-primary"
          >
            <Trash2 className="h-3 w-3" />
            {t("devtools.telemetry.clear")}
          </button>
          <button
            type="button"
            onClick={onCopy}
            className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2 py-0.5 text-[10px] text-text-secondary hover:text-text-primary"
          >
            <ClipboardCopy className="h-3 w-3" />
            {copied
              ? t("devtools.telemetry.copied")
              : t("devtools.telemetry.copy")}
          </button>
          <button
            type="button"
            onClick={onExport}
            className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2 py-0.5 text-[10px] text-text-secondary hover:text-text-primary"
          >
            <Download className="h-3 w-3" />
            {t("devtools.telemetry.export")}
          </button>
        </div>
      </div>
      <p className="mt-1 text-[11px] leading-relaxed text-text-secondary">
        {t("devtools.telemetry.hint")}
      </p>
      <ul className="mt-3 max-h-[440px] space-y-1 overflow-y-auto rounded-lg border border-hairline bg-card-bar/60 p-2 font-mono text-[10px]">
        {filteredEvents.length === 0 && (
          <li className="px-1 py-2 text-text-secondary">
            {t("devtools.telemetry.empty")}
          </li>
        )}
        {filteredEvents.map((event) => (
          <li
            key={event.id}
            className="flex flex-wrap items-baseline gap-2 rounded px-1 py-0.5"
          >
            <span className="tabular-nums text-text-secondary">
              {new Date(event.time).toLocaleTimeString()}
            </span>
            <span className="rounded bg-white/5 px-1 text-[9px] uppercase text-accent-trick">
              {event.category}
            </span>
            <span className="text-text-primary">{event.action}</span>
            {event.detail && (
              <span className="truncate text-text-secondary">
                {event.detail}
              </span>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}
