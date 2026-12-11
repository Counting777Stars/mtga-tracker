import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toAssetUrl } from "@/lib/tauri";
import { useHoverStore } from "@/stores/hoverStore";
import { useLayoutStore } from "@/stores/layoutStore";
import { useMatchStore } from "@/stores/matchStore";
import { useSettingsStore } from "@/stores/settingsStore";
import type { CardMeta } from "@/types/tracker";
import { buildCardRadialGradient, resolveIdentityStripeColor } from "./colorStyle";
import { ManaCost } from "./ManaCost";

function CardPreviewFace({
  card,
  localPath,
  faceTitle,
  enSubtitle,
  oracleText,
  typeLine,
  widthPx,
}: {
  card: CardMeta;
  localPath: string | null;
  faceTitle: string;
  enSubtitle?: string | null;
  oracleText: string;
  typeLine: string | null;
  widthPx: number;
}) {
  const [failedPath, setFailedPath] = useState<string | null>(null);
  useEffect(() => {
    setFailedPath(null);
  }, [localPath]);

  const imgFailed = failedPath !== null && failedPath === localPath;
  const src = !imgFailed ? toAssetUrl(localPath) : null;
  const stripe = resolveIdentityStripeColor(card);

  return (
    <div
      style={{ width: `${widthPx}px` }}
      className="overflow-hidden rounded-[10px] border border-white/15 bg-card-bar shadow-2xl"
    >
      {src ? (
        <img
          src={src}
          alt={faceTitle}
          onError={() => setFailedPath(localPath)}
          className="aspect-[5/7] w-full object-cover"
        />
      ) : (
        <div
          className="flex aspect-[5/7] w-full flex-col justify-between p-3 text-left"
          style={{ backgroundImage: buildCardRadialGradient(card.colors, card.types) }}
        >
          <div className="space-y-1.5 border-b border-white/10 pb-2">
            <div className="flex items-start justify-between gap-2">
              <div className="min-w-0">
                <div className="text-xs font-semibold leading-snug text-text-primary">
                  {faceTitle}
                </div>
                {enSubtitle && faceTitle !== enSubtitle && (
                  <div className="text-[10px] text-text-secondary truncate">
                    {enSubtitle}
                  </div>
                )}
              </div>
              <ManaCost manaCost={card.manaCost} size="sm" />
            </div>
            <div className="flex items-center gap-1.5 text-[10px] text-text-secondary">
              <span
                className="inline-block h-2 w-2 rounded-full"
                style={{ backgroundColor: stripe }}
              />
              <span className="truncate">{typeLine ?? card.types.join(" ")}</span>
            </div>
          </div>

          <div className="my-auto rounded-lg border border-hairline bg-black/35 p-2.5 text-[11px] leading-relaxed text-text-primary whitespace-pre-line">
            {oracleText || "—"}
          </div>

          <div className="flex items-center justify-between text-[10px] text-text-secondary tabular-nums pt-1">
            <span>
              {card.setCode} · {card.rarity.toUpperCase()}
            </span>
            <span>#{card.arenaId}</span>
          </div>
        </div>
      )}
    </div>
  );
}

export function CardHoverPreview() {
  const { t } = useTranslation();
  const activeHover = useHoverStore((s) => s.activeHover);
  const gameRect = useLayoutStore((s) => s.gameRect);
  const preferredArtLang = useSettingsStore((s) => s.preferredArtLang);
  const formatKey = useMatchStore((s) => s.liveSnapshot?.formatKey ?? null);

  // Phase 3e R3：中英混排/补充条会让固定估值失效，改为实测整块预览高度并钳制。
  const contentRef = useRef<HTMLDivElement | null>(null);
  const [measured, setMeasured] = useState<{ key: string; height: number }>({
    key: "",
    height: 0,
  });
  const hoverKey = activeHover
    ? `${activeHover.payload.card.arenaId}:${activeHover.payload.card.isDfc ? "dfc" : "single"}`
    : "";

  useLayoutEffect(() => {
    const el = contentRef.current;
    if (!el || !hoverKey) {
      return;
    }
    // Batch 1：可见性由「当前卡是否已实测」派生，而不是先显示再清除——
    // useLayoutEffect 先于 useEffect 执行，旧写法会先画一帧再被清成 opacity:0。
    const measure = () => {
      const height = el.getBoundingClientRect().height;
      setMeasured((prev) =>
        prev.key === hoverKey && Math.abs(prev.height - height) < 0.5
          ? prev
          : { key: hoverKey, height }
      );
    };
    measure();
    const observer =
      typeof ResizeObserver !== "undefined" ? new ResizeObserver(measure) : null;
    observer?.observe(el);
    return () => observer?.disconnect();
  }, [hoverKey, preferredArtLang]);

  if (!activeHover) {
    return null;
  }

  const { payload, anchorRect } = activeHover;
  const { card, draftCandidate, threatItem, trickTags } = payload;
  const isLimitedContext =
    Boolean(draftCandidate) ||
    Boolean(threatItem) ||
    Boolean(trickTags && trickTags.length > 0) ||
    Boolean(formatKey?.toLowerCase().startsWith("limited"));
  const showLimitedInsight = Boolean(card.limitedRating) || isLimitedContext;
  // 卡面内容（卡名/卡图/规则文本）只看卡牌语言，与界面语言 locale 完全解耦
  const isCardZh = preferredArtLang === "zh";

  const faceWidth = card.isDfc ? 210 : 240;
  const totalWidth = card.isDfc ? faceWidth * 2 + 8 : faceWidth;
  const fallbackHeight = card.isDfc ? 372 : 418;
  const isMeasured = measured.key === hoverKey && measured.height > 0;
  const estimatedHeight = isMeasured ? measured.height : fallbackHeight;

  const safeX = (gameRect.safeViewport?.x ?? gameRect.x) - gameRect.x;
  const safeY = (gameRect.safeViewport?.y ?? gameRect.y) - gameRect.y;
  const safeW = gameRect.safeViewport?.width || gameRect.width || 1280;
  const safeH = gameRect.safeViewport?.height || gameRect.height || 720;

  // Flip automatically left/right depending on safe 16:9 viewport space
  const rightSpace = safeX + safeW - (anchorRect.x + anchorRect.width);
  const leftSpace = anchorRect.x - safeX;
  const showRight = rightSpace >= totalWidth + 20 || leftSpace < totalWidth + 20;
  const rawLeft = showRight
    ? anchorRect.x + anchorRect.width + 12
    : anchorRect.x - totalWidth - 12;
  const left = Math.max(safeX + 8, Math.min(safeX + safeW - totalWidth - 8, rawLeft));
  const top = Math.max(safeY + 8, Math.min(safeY + safeH - estimatedHeight - 8, anchorRect.y));

  const frontTitle =
    isCardZh && card.nameZh
      ? card.nameZh.split(" // ")[0]
      : card.nameEn.split(" // ")[0];
  const backTitle = isCardZh
    ? card.backZhName || card.nameEn.split(" // ")[1] || t("overlay.backFace")
    : card.nameEn.split(" // ")[1] || t("overlay.backFace");
  const frontText = isCardZh && card.zhText ? card.zhText : card.enText;
  const backText = isCardZh ? card.backZhText || "" : "";
  const needsZhSupplemental =
    isCardZh && Boolean(card.localFrontImgPath) && card.frontImgLang === "en" && Boolean(card.zhText);

  return (
    <div
      ref={contentRef}
      style={{
        left: `${left}px`,
        top: `${top}px`,
        width: `${totalWidth}px`,
        maxHeight: Math.max(160, safeH - 16),
        overflowY: "auto",
        opacity: isMeasured ? 1 : 0,
      }}
      className="pointer-events-none fixed z-50 space-y-2 transition duration-180 ease-hdt-ease"
    >
      <div className="flex items-start gap-2">
        <CardPreviewFace
          card={card}
          localPath={card.localFrontImgPath}
          faceTitle={frontTitle}
          enSubtitle={isCardZh ? card.nameEn.split(" // ")[0] : null}
          oracleText={frontText}
          typeLine={isCardZh ? card.typeLineZh : null}
          widthPx={faceWidth}
        />
        {card.isDfc && (
          <CardPreviewFace
            card={card}
            localPath={card.localBackImgPath}
            faceTitle={backTitle}
            enSubtitle={isCardZh ? card.nameEn.split(" // ")[1] ?? null : null}
            oracleText={backText}
            typeLine={null}
            widthPx={faceWidth}
          />
        )}
      </div>

      {/* Compact ZH Oracle strip when EN image is rendered in ZH mode */}
      {needsZhSupplemental && (
        <div className="max-h-[38vh] overflow-y-auto rounded-lg frosted-panel px-3 py-2 text-[10px] leading-relaxed text-text-primary shadow-xl">
          <div className="mb-0.5 text-[10px] font-semibold text-accent-trick">
            {t("overlay.zhOracleToggle")} · {frontTitle}
          </div>
          <div className="whitespace-pre-line">{card.zhText}</div>
        </div>
      )}

      {/* Limited insight strip: 17Lands / Threat / Trick sections (Issue #64) */}
      {showLimitedInsight && (
        <div className="space-y-1.5 rounded-lg frosted-panel px-3 py-2 text-[11px] text-text-primary shadow-xl">
          {draftCandidate && (
            <div className="flex items-center justify-between gap-2 tabular-nums">
              <span className="font-semibold text-accent-pro">
                #{draftCandidate.rank} · {t("overlay.hoverScore")}{" "}
                {draftCandidate.score.toFixed(1)}
              </span>
              <span className="text-text-secondary">
                {t("overlay.hoverSynergy")}{" "}
                <span
                  className={
                    draftCandidate.synergyDelta >= 0
                      ? "text-accent-picked"
                      : "text-threat-A"
                  }
                >
                  {draftCandidate.synergyDelta >= 0 ? "+" : ""}
                  {draftCandidate.synergyDelta.toFixed(1)}
                </span>
              </span>
            </div>
          )}

          <div className="space-y-0.5">
            <div className="text-[9px] font-semibold uppercase tracking-wide text-accent-pro">
              17Lands
            </div>
            {card.limitedRating ? (
              <div className="flex flex-wrap items-center gap-x-1.5 gap-y-0.5 text-[10px] tabular-nums text-text-secondary">
                <span>
                  GIH WR{" "}
                  <strong className="text-text-primary">
                    {card.limitedRating.gihWr != null
                      ? `${(card.limitedRating.gihWr * 100).toFixed(1)}%`
                      : "—"}
                  </strong>
                </span>
                <span>·</span>
                <span>
                  IWD{" "}
                  <strong className="text-text-primary">
                    {card.limitedRating.iwd != null
                      ? `${(card.limitedRating.iwd * 100).toFixed(1)}pp`
                      : "—"}
                  </strong>
                </span>
                <span>·</span>
                <span>
                  {t("overlay.hoverAlsa")}{" "}
                  <strong className="text-text-primary">
                    {card.limitedRating.alsa != null
                      ? card.limitedRating.alsa.toFixed(1)
                      : "—"}
                  </strong>
                </span>
                {card.limitedRating.grade && (
                  <>
                    <span>·</span>
                    <strong className="text-text-primary">
                      {card.limitedRating.grade}
                    </strong>
                  </>
                )}
              </div>
            ) : (
              <div className="text-[10px] text-text-secondary">
                {t("overlay.cardInsight.noRating")}
              </div>
            )}
            {draftCandidate && draftCandidate.reasons.length > 0 && (
              <div className="text-[10px] leading-snug text-text-secondary">
                {draftCandidate.reasons.join(" · ")}
              </div>
            )}
          </div>

          {threatItem && (
            <div className="space-y-0.5 border-t border-white/5 pt-1">
              <div className="text-[9px] font-semibold uppercase tracking-wide text-threat-A">
                {t("overlay.cardInsight.threat")}
              </div>
              <div className="flex items-center gap-1.5 text-[10px] tabular-nums">
                <span
                  className={`font-semibold ${
                    threatItem.tier === "S" ? "text-threat-S" : "text-threat-A"
                  }`}
                >
                  [{threatItem.tier}]
                </span>
                <span className="text-text-secondary">
                  {t("overlay.cardInsight.threatScore", {
                    score: threatItem.threatScore,
                  })}
                </span>
              </div>
              {threatItem.reasons.length > 0 && (
                <div className="text-[10px] leading-snug text-text-secondary">
                  {threatItem.reasons.join(" · ")}
                </div>
              )}
            </div>
          )}

          {trickTags && trickTags.length > 0 && (
            <div className="space-y-0.5 border-t border-white/5 pt-1">
              <div className="text-[9px] font-semibold uppercase tracking-wide text-accent-trick">
                {t("overlay.cardInsight.tricks")}
              </div>
              <div className="text-[10px] text-accent-trick">
                {trickTags.join(" · ")}
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
