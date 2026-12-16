import { AlertTriangle } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { AppError } from "@/types/tracker";

export interface ErrorBannerProps {
  error: AppError;
}

export function ErrorBanner({ error }: ErrorBannerProps) {
  const { t } = useTranslation();

  return (
    <div className="flex items-start gap-3 rounded-xl border border-threat-S/40 bg-threat-S/10 p-4 text-sm">
      <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-threat-S" />
      <div className="space-y-1">
        <div className="font-medium text-text-primary">
          {t(`errors.${error.code}`, {
            defaultValue: t("errors.UNKNOWN"),
          })}
        </div>
        <div className="text-xs text-text-secondary">
          [{error.code}]
          {error.retryable ? ` · ${t("errors.retryHint")}` : ""}
        </div>
      </div>
    </div>
  );
}
