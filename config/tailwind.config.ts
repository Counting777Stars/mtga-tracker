import type { Config } from "tailwindcss";

const config: Config = {
  // 本文件住在 config/，用对象式 content + relative 让路径相对于本文件解析（Tailwind 3.4 的写法）。
  content: {
    relative: true,
    files: ["../src/index.html", "../src/**/*.{ts,tsx}"],
  },
  theme: {
    extend: {
      colors: {
        "overlay-panel": "var(--bg-overlay-panel)",
        "card-bar": "var(--bg-card-bar)",
        dashboard: "#0F1115",
        surface: "#171A21",
        hairline: "rgba(255, 255, 255, 0.08)",
        "edit-mode": "rgba(56, 189, 248, 0.75)",
        "text-primary": "var(--text-primary)",
        "text-secondary": "var(--text-secondary)",
        "threat-S": "#EF4444",
        "threat-A": "#F59E0B",
        "accent-trick": "var(--accent-trick)",
        "accent-picked": "#22C55E",
        "accent-pro": "#EAB308",
        "accent-pro-purple": "#A855F7",
        "mana-W": "#F8F4E3",
        "mana-U": "#3B82F6",
        "mana-B": "#7C3AED",
        "mana-R": "#EF4444",
        "mana-G": "#22C55E",
        "mana-M": "#EAB308",
        "mana-C": "#94A3B8",
        "mana-L": "#A16207",
      },
      fontFamily: {
        sans: [
          "Inter",
          "Segoe UI",
          "PingFang SC",
          "Noto Sans SC",
          "HarmonyOS Sans SC",
          "Microsoft YaHei UI",
          "Microsoft YaHei",
          "sans-serif",
        ],
      },
      transitionTimingFunction: {
        "hdt-ease": "cubic-bezier(0.16, 1, 0.3, 1)",
      },
      transitionDuration: {
        "180": "180ms",
        "250": "250ms",
      },
    },
  },
  plugins: [],
};

export default config;
