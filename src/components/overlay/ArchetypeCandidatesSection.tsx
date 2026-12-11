import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Layers } from "lucide-react";
import { useMatchStore } from "@/stores/matchStore";
import { useOverlayMatchView } from "@/lib/overlayView";

/**
 * 4B-3 收缩版：非限制赛只保留「基本牌库识别」。
 *
 * 显示轻量预测信封里的 Top-3 原型候选与置信度；不展示威胁/开放费用互动、
 * 不展示完整典型套牌（后者作为远景目标后置）。争锋在已识别指挥官时显示指挥官名。
 * 本区无点击交互，因此不注册 Hotzone。
 */
export function ArchetypeCandidatesSection() {
  const { t } = useTranslation();
  const match = useOverlayMatchView();
  const cardCache = useMatchStore((s) => s.cardCache);
  const ensureCards = useMatchStore((s) => s.ensureCards);

  const candidates = match.archetypeCandidates ?? [];
  const commanderId = match.opponentCommanderGrpId;
  const commander =
    typeof commanderId === "number" ? cardCache[commanderId] : undefined;

  useEffect(() => {
    if (typeof commanderId === "number") {
      ensureCards([commanderId]);
    }
  }, [commanderId, ensureCards]);

  if (candidates.length === 0 && !commander) {
    return null;
  }

  return (
    <div className="space-y-1 rounded-lg border border-white/5 bg-black/35 px-2 py-1.5">
      <div className="flex items-center gap-1.5 text-[10px] font-semibold text-text-secondary">
        <Layers className="h-3 w-3 shrink-0 text-accent-pro" />
        <span className="truncate">{t("overlay.archetypeIdentify.title")}</span>
      </div>

      {candidates.length > 0 && (
        <div className="space-y-0.5">
          <div className="text-[9px] text-text-secondary/80">
            {t("overlay.archetypeIdentify.candidates")}
          </div>
          {candidates.map((candidate) => (
            <div
              key={candidate.id}
              className="flex items-center justify-between gap-2 rounded bg-white/5 px-1.5 py-1 text-[10px]"
            >
              <span className="min-w-0 truncate text-text-primary">
                {candidate.name}
              </span>
              <span className="shrink-0 tabular-nums text-text-secondary">
                {t("overlay.archetypeIdentify.confidence", {
                  value: Math.round(candidate.confidence * 100),
                })}
              </span>
            </div>
          ))}
        </div>
      )}

      {commander && (
        <p className="text-[9px] text-text-secondary">
          {t("overlay.archetypeIdentify.commander", {
            name: commander.nameZh ?? commander.nameEn,
          })}
        </p>
      )}

      <p className="text-[9px] leading-tight text-text-secondary/70">
        {t("overlay.archetypeIdentify.notice")}
      </p>
    </div>
  );
}
