import { Bug, Home, Settings, Sparkles, Swords } from "lucide-react";
import { useTranslation } from "react-i18next";
import { dashboardNavItems, type DashboardPage } from "@/lib/dashboardNav";
import { useSettingsStore } from "@/stores/settingsStore";

const ICONS: Record<DashboardPage, typeof Home> = {
  home: Home,
  matches: Swords,
  limited: Sparkles,
  settings: Settings,
  devtools: Bug,
};

interface DashboardSidebarProps {
  page: DashboardPage;
  onNavigate: (page: DashboardPage) => void;
}

export function DashboardSidebar({ page, onNavigate }: DashboardSidebarProps) {
  const { t } = useTranslation();
  const developerMode = useSettingsStore((s) => s.developerMode);
  const items = dashboardNavItems(developerMode);

  return (
    <nav className="w-44 shrink-0 self-start rounded-xl border border-hairline bg-surface/70 p-2">
      <ul className="flex flex-col gap-1">
        {items.map((item) => {
          const Icon = ICONS[item.page];
          const active = item.page === page;
          return (
            <li key={item.page}>
              <button
                type="button"
                onClick={() => onNavigate(item.page)}
                aria-current={active ? "page" : undefined}
                className={`flex w-full items-center gap-2.5 rounded-lg px-3 py-2 text-left text-sm transition duration-180 ease-hdt-ease ${
                  active
                    ? "bg-accent-trick/15 font-medium text-accent-trick ring-1 ring-inset ring-accent-trick/30"
                    : "text-text-secondary hover:bg-white/5 hover:text-text-primary"
                }`}
              >
                <Icon className="h-4 w-4" />
                <span>{t(item.labelKey)}</span>
              </button>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
