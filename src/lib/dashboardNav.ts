export type DashboardPage =
  | "home"
  | "matches"
  | "limited"
  | "settings"
  | "devtools";

export interface DashboardNavItem {
  page: DashboardPage;
  labelKey: string;
}

/** 基础四导航（Neon D-Q5 裁决）。 */
export const DASHBOARD_NAV_ITEMS: DashboardNavItem[] = [
  { page: "home", labelKey: "nav.home" },
  { page: "matches", labelKey: "nav.matches" },
  { page: "limited", labelKey: "nav.limited" },
  { page: "settings", labelKey: "nav.settings" },
];

/** 第 5 个顶级页面：仅开发者模式开启时可见（Issue #28 A1）。 */
export const DEVTOOLS_NAV_ITEM: DashboardNavItem = {
  page: "devtools",
  labelKey: "nav.devtools",
};

export const DEFAULT_DASHBOARD_PAGE: DashboardPage = "home";

export function dashboardNavItems(developerMode: boolean): DashboardNavItem[] {
  return developerMode
    ? [...DASHBOARD_NAV_ITEMS, DEVTOOLS_NAV_ITEM]
    : DASHBOARD_NAV_ITEMS;
}

export function isDashboardPage(
  value: string | null | undefined
): value is DashboardPage {
  return (
    value === DEVTOOLS_NAV_ITEM.page ||
    DASHBOARD_NAV_ITEMS.some((item) => item.page === value)
  );
}
