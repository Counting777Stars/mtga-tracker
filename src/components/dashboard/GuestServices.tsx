import { useTranslation } from "react-i18next";
import { ArrowLeft, ChevronRight, Crown, Layers, Server, Sparkles, Swords, UserRound } from "lucide-react";

export type ServiceView = "account" | "pro";
type Destination = "tracker" | "picks" | "build" | "settings";

export function ServiceButtons({ onOpen, view }: {
  onOpen: (view: ServiceView) => void;
  view: ServiceView | null;
}) {
  const { t } = useTranslation();
  return <div className="flex flex-wrap items-center gap-2 px-3 py-2 text-xs">
    <button className="flex items-center gap-2 rounded-lg border border-amber-400/40 bg-amber-400/5 px-3 py-2 font-semibold text-accent-pro hover:bg-amber-400/15"
      type="button" aria-pressed={view === "pro"} onClick={() => onOpen("pro")}>
      <Crown size={16} />{t("services.pro")}
    </button>
    <button className="flex items-center gap-2 rounded-lg border border-hairline px-3 py-2 hover:bg-white/10"
      type="button" aria-pressed={view === "account"} onClick={() => onOpen("account")}>
      <UserRound size={16} />{t("services.account")}
    </button>
  </div>;
}

export function GuestServices({ view, onBack, onGo }: {
  view: ServiceView;
  onBack: () => void;
  onGo: (destination: Destination) => void;
}) {
  const { t } = useTranslation();
  const account = view === "account";
  const Emblem = account ? UserRound : Crown;
  return <section className="space-y-5">
    <div className="flex items-center justify-between border-b border-hairline pb-3">
      <h2 className="font-semibold text-accent-trick">{t("services."+view)}</h2>
      <button type="button" className="flex items-center gap-2 text-sm text-text-secondary hover:text-white" onClick={onBack}>
        <ArrowLeft size={16} />{t("services.back")}
      </button>
    </div>
    <div className="relative isolate overflow-hidden rounded-xl border border-amber-300/20 bg-gradient-to-r from-slate-900 via-slate-800 to-amber-900/40 p-6">
      <Emblem aria-hidden="true" strokeWidth={0.8} className="absolute -right-3 -top-5 -z-10 h-56 w-56 -rotate-12 text-amber-300/10" />
      <p className="flex items-center gap-2 text-xs font-medium text-accent-pro"><Emblem size={17} />{t("services.guest")}</p>
      <h3 className="my-3 text-xl font-bold">{t(account ? "services.local" : "services.title")}</h3>
      <p className="max-w-xl text-sm leading-6 text-slate-300">{t(account ? "services.accountInfo" : "services.proInfo")}</p>
    </div>
    <div className="flex flex-wrap items-center gap-4 rounded-xl border border-hairline bg-surface p-4 text-sm">
      <Server className="text-accent-trick" size={20} />
      <div className="flex-1">
        <h3>{t("work.source")}</h3>
        <p className="mt-1 text-xs text-text-secondary" role="status">{t("work.provider")}</p>
      </div>
    </div>
    <h3 className="font-semibold">{t("services.available")}</h3>
    <div className="grid gap-3 md:grid-cols-3">
      {([["tracker",Swords],["picks",Sparkles],["build",Layers]] as const).map(([key,Icon]) =>
        <button key={key} type="button" onClick={() => onGo(key)}
          className="flex flex-col gap-3 rounded-xl border border-hairline bg-surface p-5 text-left hover:border-accent-trick">
          <Icon className="text-accent-trick" />
          <span className="flex w-full items-center justify-between text-sm font-semibold">{t("playerHub."+key)}<ChevronRight size={16} /></span>
          <span className="text-xs leading-5 text-text-secondary">{t("services."+key)}</span>
        </button>)}
    </div>
  </section>;
}
