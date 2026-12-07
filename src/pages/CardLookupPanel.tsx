import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type FormEvent,
} from "react";
import { Search } from "lucide-react";
import { useTranslation } from "react-i18next";
import { CardImageSlot } from "@/components/dashboard/CardImageSlot";
import { getDbStats, lookupCard, normalizeAppError } from "@/lib/tauri";
import { useSettingsStore } from "@/stores/settingsStore";
import type { AppError, CardMeta, DbStats } from "@/types/tracker";

function parseManaTokens(manaCost: string): string[] {
  const matches = manaCost.match(/\{([^}]+)\}/g);
  if (!matches) {
    return [];
  }
  return matches.map((token) =>
    token.slice(1, -1).replace(/\//g, "").toLowerCase()
  );
}

export interface CardLookupPanelProps {
  onDbStatsChange: (stats: DbStats) => void;
  onErrorStateChange: (error: AppError | null) => void;
}

export function CardLookupPanel({
  onDbStatsChange,
  onErrorStateChange,
}: CardLookupPanelProps) {
  const { t } = useTranslation();
  const preferredArtLang = useSettingsStore((s) => s.preferredArtLang);

  const [arenaIdInput, setArenaIdInput] = useState("98316");
  const [fetchImages, setFetchImages] = useState(true);
  const [lookingUp, setLookingUp] = useState(false);
  const [cardResult, setCardResult] = useState<CardMeta | null>(null);
  const lookupSeqRef = useRef(0);

  const performLookup = useCallback(
    async (arenaId: number, artLang: "zh" | "en", shouldFetchImages: boolean) => {
      const seq = ++lookupSeqRef.current;
      setLookingUp(true);
      onErrorStateChange(null);
      try {
        const card = await lookupCard(arenaId, artLang, shouldFetchImages);
        if (seq !== lookupSeqRef.current) {
          return;
        }
        setCardResult(card);
        const stats = await getDbStats();
        if (seq === lookupSeqRef.current) {
          onDbStatsChange(stats);
        }
      } catch (err) {
        if (seq === lookupSeqRef.current) {
          onErrorStateChange(normalizeAppError(err));
          setCardResult(null);
        }
      } finally {
        if (seq === lookupSeqRef.current) {
          setLookingUp(false);
        }
      }
    },
    []
  );

  // 卡牌语言切换（本窗口按钮或另一窗口广播）后，按新语言重新拉取已打开的查卡结果
  const lastArtLangRef = useRef(preferredArtLang);
  useEffect(() => {
    if (lastArtLangRef.current === preferredArtLang) {
      return;
    }
    lastArtLangRef.current = preferredArtLang;
    if (cardResult) {
      void performLookup(cardResult.arenaId, preferredArtLang, fetchImages);
    }
  }, [preferredArtLang, cardResult, fetchImages, performLookup]);

  const handleLookup = async (e: FormEvent) => {
    e.preventDefault();
    const parsed = Number.parseInt(arenaIdInput.trim(), 10);
    if (!Number.isFinite(parsed) || parsed <= 0) {
      onErrorStateChange({
        code: "INVALID_INPUT",
        message: t("errors.INVALID_INPUT"),
        retryable: false,
      });
      return;
    }
    await performLookup(parsed, preferredArtLang, fetchImages);
  };

  const manaTokens = cardResult ? parseManaTokens(cardResult.manaCost) : [];
  const displayCardTitle = cardResult
    ? preferredArtLang === "zh"
      ? cardResult.nameZh || cardResult.nameEn
      : cardResult.nameEn
    : "";
  const displayCardSubtitleName =
    cardResult && preferredArtLang === "zh" && cardResult.nameZh ? cardResult.nameEn : null;

  return (
    <section className="rounded-xl border border-hairline bg-surface p-4 space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <Search className="h-4 w-4 text-accent-trick" />
          <h2 className="text-sm font-semibold">{t("lookup.title")}</h2>
        </div>

        <form
          onSubmit={(e) => void handleLookup(e)}
          className="flex flex-wrap items-center gap-3"
        >
          <label className="flex items-center gap-2 text-xs text-text-secondary cursor-pointer">
            <input
              type="checkbox"
              checked={fetchImages}
              onChange={(e) => setFetchImages(e.target.checked)}
              className="rounded border-hairline bg-card-bar"
            />
            <span>{t("lookup.fetchImages")}</span>
          </label>

          <input
            type="text"
            value={arenaIdInput}
            onChange={(e) => setArenaIdInput(e.target.value)}
            placeholder={t("lookup.placeholder")}
            className="w-56 rounded-lg border border-hairline bg-card-bar px-3 py-1.5 text-xs tabular-nums text-text-primary placeholder:text-text-secondary focus:border-accent-trick focus:outline-none"
          />

          <button
            type="submit"
            disabled={lookingUp}
            className="rounded-lg bg-accent-trick px-4 py-1.5 text-xs font-semibold text-black transition duration-180 ease-hdt-ease hover:brightness-110 disabled:opacity-50"
          >
            {lookingUp ? t("lookup.searching") : t("lookup.search")}
          </button>
        </form>
      </div>

      {!cardResult ? (
        <div className="rounded-lg border border-hairline bg-card-bar/60 p-6 text-center text-xs text-text-secondary">
          {t("lookup.emptyHint")}
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
          {/* Metadata & Oracle */}
          <div className="lg:col-span-6 space-y-3">
            <div className="rounded-lg border border-hairline bg-card-bar p-4 space-y-2">
              <div className="flex items-start justify-between gap-2">
                <div>
                  <div className="text-base font-semibold">
                    {displayCardTitle}
                  </div>
                  <div className="text-xs text-text-secondary">
                    {displayCardSubtitleName ? `${displayCardSubtitleName} · ` : ""}
                    {cardResult.setCode} · #
                    <span className="tabular-nums">
                      {cardResult.arenaId}
                    </span>
                  </div>
                </div>
                <div className="flex items-center gap-1">
                  {manaTokens.map((sym, idx) => (
                    <i
                      key={`${sym}-${idx}`}
                      className={`ms ms-cost ms-${sym} text-sm`}
                    />
                  ))}
                </div>
              </div>

              <div className="flex flex-wrap gap-2 pt-1 text-xs tabular-nums">
                <span className="rounded-full border border-hairline bg-surface px-2.5 py-0.5 text-text-secondary">
                  {cardResult.rarity}
                </span>
                <span className="rounded-full border border-hairline bg-surface px-2.5 py-0.5 text-text-secondary">
                  {t("lookup.orderMythic")}: {cardResult.orderMythic}
                </span>
                <span className="rounded-full border border-hairline bg-surface px-2.5 py-0.5 text-text-secondary">
                  {t("lookup.orderColor")}: {cardResult.orderColor}
                </span>
                <span className="rounded-full border border-hairline bg-surface px-2.5 py-0.5 text-text-secondary">
                  {cardResult.isDfc
                    ? t("lookup.dfcYes")
                    : t("lookup.dfcNo")}
                </span>
              </div>
            </div>

            <div className="rounded-lg border border-hairline bg-card-bar p-4 space-y-2 text-xs">
              <div className="font-semibold text-text-secondary">
                {t("lookup.zhOracle")}
              </div>
              <p className="whitespace-pre-line leading-relaxed text-text-primary">
                {cardResult.zhText || "—"}
              </p>
              {cardResult.typeLineZh && (
                <div className="text-text-secondary">
                  {cardResult.typeLineZh}
                </div>
              )}
            </div>

            <div className="rounded-lg border border-hairline bg-card-bar p-4 space-y-2 text-xs">
              <div className="font-semibold text-text-secondary">
                {t("lookup.enOracle")}
              </div>
              <p className="whitespace-pre-line leading-relaxed text-text-primary">
                {cardResult.enText || "—"}
              </p>
            </div>

            {cardResult.isDfc && (
              <div className="rounded-lg border border-hairline bg-card-bar p-4 space-y-1 text-xs">
                <div className="font-semibold text-text-secondary">
                  {t("lookup.backOracle")}:{" "}
                  {cardResult.backZhName ?? "—"}
                </div>
                <p className="whitespace-pre-line leading-relaxed text-text-primary">
                  {cardResult.backZhText || "—"}
                </p>
              </div>
            )}
          </div>

          {/* Cached Local Images rendered via convertFileSrc() */}
          <div className="lg:col-span-6 space-y-3">
            <div className="space-y-1">
              <div className="text-xs text-text-secondary">
                {t("lookup.cropLabel")}
              </div>
              <CardImageSlot
                localPath={cardResult.localArtCropPath}
                alt={`${cardResult.nameEn} crop`}
                colors={cardResult.colors}
                emptyLabel={t("lookup.noImage")}
                aspectClass="h-28 w-full"
              />
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div className="space-y-1">
                <div className="text-xs text-text-secondary">
                  {t("lookup.frontLabel")} ({cardResult.frontImgLang.toUpperCase()})
                </div>
                <CardImageSlot
                  localPath={cardResult.localFrontImgPath}
                  alt={cardResult.nameEn}
                  colors={cardResult.colors}
                  emptyLabel={t("lookup.noImage")}
                  aspectClass="aspect-[5/7] w-full"
                />
              </div>

              {cardResult.isDfc && (
                <div className="space-y-1">
                  <div className="text-xs text-text-secondary">
                    {t("lookup.backLabel")}
                  </div>
                  <CardImageSlot
                    localPath={cardResult.localBackImgPath}
                    alt={`${cardResult.nameEn} back`}
                    colors={cardResult.colors}
                    emptyLabel={t("lookup.noImage")}
                    aspectClass="aspect-[5/7] w-full"
                  />
                </div>
              )}
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
