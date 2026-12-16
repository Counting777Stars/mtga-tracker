import { AlertTriangle, CheckCircle2 } from "lucide-react";

export interface StatusRowProps {
  label: string;
  value: string;
  ok: boolean;
  neutral?: boolean;
  mono?: boolean;
  tooltip?: string;
}

export function StatusRow({
  label,
  value,
  ok,
  neutral = false,
  mono = false,
  tooltip,
}: StatusRowProps) {
  return (
    <div className="flex items-center justify-between gap-4 rounded-lg border border-hairline bg-card-bar px-3 py-2">
      <span className="text-text-secondary shrink-0">{label}</span>
      <div className="flex items-center gap-1.5 min-w-0">
        {ok ? (
          <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-accent-picked" />
        ) : neutral ? (
          <span className="h-2 w-2 rounded-full bg-text-secondary shrink-0" />
        ) : (
          <AlertTriangle className="h-3.5 w-3.5 shrink-0 text-threat-A" />
        )}
        <span
          className={`truncate ${mono ? "font-mono text-[11px]" : ""}`}
          title={tooltip ?? value}
        >
          {value}
        </span>
      </div>
    </div>
  );
}
