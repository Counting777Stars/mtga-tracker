import type { DraftReason } from "@/types/tracker";

type Translate = (key: string, options?: Record<string, unknown>) => string;

/** Render a structured live draft reason, preserving its interpolation value. */
export function formatDraftReason(reason: DraftReason, t: Translate): string {
  return t(reason.key, {
    value: reason.value ?? "",
    defaultValue: reason.key,
  });
}
