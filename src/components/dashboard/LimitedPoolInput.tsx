import { useTranslation } from "react-i18next";

import type { ResolveLimitedPoolResult } from "@/types/tracker";

export interface LimitedPoolInputProps {
  value: string;
  onChange: (value: string) => void;
  setCode: string;
  onSetCode: (value: string) => void;
  resolution: ResolveLimitedPoolResult | null;
  resolving: boolean;
  fallbackCount: number;
}

export function LimitedPoolInput({
  value,
  onChange,
  setCode,
  onSetCode,
  resolution,
  resolving,
  fallbackCount,
}: LimitedPoolInputProps) {
  const { t } = useTranslation();
  return (
    <div className="space-y-1.5 rounded-lg border border-hairline bg-card-bar/40 p-2">
      <div className="text-[11px] font-medium text-text-secondary">
        {t("limited.workbench.pastePool")}
      </div>
      <textarea
        value={value}
        onChange={(event) => onChange(event.target.value)}
        rows={4}
        spellCheck={false}
        placeholder={t("limited.workbench.pasteHint")}
        className="w-full resize-y rounded-md border border-hairline bg-black/30 p-1.5 font-mono text-[10px] text-text-primary outline-none focus:border-accent-trick/60"
      />
      {resolving && (
        <div className="text-[10px] text-text-secondary">
          {t("limited.workbench.resolving")}
        </div>
      )}
      {!resolving && resolution && (
        <div className="space-y-1">
          <div className="text-[10px] text-text-secondary">
            {t("limited.workbench.resolved", {
              resolved: resolution.resolvedCount,
              basics: resolution.basicLandsSkipped,
            })}
          </div>
          {resolution.unresolved.length > 0 && (
            <div className="rounded border border-threat-S/40 bg-threat-S/10 px-1.5 py-1 text-[10px] text-threat-S">
              <div>
                {t("limited.workbench.unresolved", {
                  count: resolution.unresolved.length,
                })}
              </div>
              <ul className="mt-0.5 max-h-20 space-y-0.5 overflow-auto font-mono">
                {resolution.unresolved.slice(0, 12).map((item) => (
                  <li key={`${item.line}-${item.raw}`} className="truncate">
                    #{item.line}: {item.raw}
                  </li>
                ))}
              </ul>
            </div>
          )}
        </div>
      )}
      <div className="flex items-center gap-1.5">
        <input
          value={setCode}
          onChange={(event) => onSetCode(event.target.value.toUpperCase())}
          maxLength={8}
          aria-label={t("limited.workbench.setCode")}
          className="w-16 rounded-md border border-hairline bg-black/30 px-1.5 py-1 text-[10px] uppercase text-text-primary outline-none"
        />
        <span className="text-[10px] text-text-secondary">
          {resolution ? resolution.arenaIds.length : fallbackCount} IDs
        </span>
      </div>
    </div>
  );
}
