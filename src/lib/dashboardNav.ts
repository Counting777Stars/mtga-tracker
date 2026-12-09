export type DashboardPage = "home" | "matches" | "limited" | "settings";

export interface DashboardNavItem {
  page: DashboardPage;
  labelKey: string;
}

/** Phase 3d-3：Dashboard 四导航（Neon D-Q5 裁决）。 */
export const DASHBOARD_NAV_ITEMS: DashboardNavItem[] = [
  { page: "home", labelKey: "nav.home" },
  { page: "matches", labelKey: "nav.matches" },
  { page: "limited", labelKey: "nav.limited" },
  { page: "settings", labelKey: "nav.settings" },
];

export const DEFAULT_DASHBOARD_PAGE: DashboardPage = "home";

export function isDashboardPage(
  value: string | null | undefined
): value is DashboardPage {
  return DASHBOARD_NAV_ITEMS.some((item) => item.page === value);
}
