import path from "path";
import react from "@vitejs/plugin-react";
import autoprefixer from "autoprefixer";
import tailwindcss from "tailwindcss";
import { defineConfig } from "vite";

// 本文件住在 config/，项目根是它上一级；所有路径都用绝对路径推导，避免依赖 cwd。
const projectRoot = path.resolve(__dirname, "..");
const srcRoot = path.join(projectRoot, "src");

/**
 * 移除第三方 CSS 夹带的 WotC 版权字体，并裁剪 Mana 图标字体格式。
 *
 * `mana-font` 的 `mana.min.css` 同时声明了 `Mana`（SIL OFL，项目在用）与
 * `MPlantin`（WotC 卡面字体，项目零使用）两组 `@font-face`；直接整包 import 会把
 * `mplantin.*` + Mana 的 eot/svg/ttf 一并 emit 到 `dist/assets`（约 3.5MB，且
 * MPlantin 违反 AGENTS 红线 2）。这里在 Vite url-rewrite 之前按 AST 处理：
 * - 删除 `MPlantin` 的 `@font-face`；
 * - `Mana` 的 `src` 只保留 `woff2` + `woff`（WebView2/Chromium 均支持）；
 * 构建后由 `tools/check_dist_assets.py` 做硬断言，防止回归。
 */
const stripBundledWotcFonts = () => ({
  postcssPlugin: "mtga-strip-bundled-wotc-fonts",
  Once(root: { walkAtRules: (name: string, cb: (rule: any) => void) => void }) {
    root.walkAtRules("font-face", (rule: any) => {
      const decls: any[] = rule.nodes ?? [];
      const familyDecl = decls.find(
        (node) => node.type === "decl" && node.prop === "font-family"
      );
      const family = String(familyDecl?.value ?? "").toLowerCase();
      if (family.includes("mplantin")) {
        rule.remove();
        return;
      }
      if (family.includes("mana")) {
        // 原 CSS 有两条 `src` 声明（legacy eot + 多格式 modern），全部收敛为第一条。
        let keptSrc = false;
        for (const node of [...decls]) {
          if (node.type !== "decl" || node.prop !== "src") {
            continue;
          }
          if (!keptSrc) {
            node.value =
              'url("../fonts/mana.woff2") format("woff2"), url("../fonts/mana.woff") format("woff")';
            keptSrc = true;
          } else {
            node.remove();
          }
        }
      }
    });
  },
});

export default defineConfig({
  // 入口 index.html 已收进 src/，因此把 vite root 也指到 src。
  root: srcRoot,
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  resolve: {
    alias: {
      "@": srcRoot,
    },
  },
  build: {
    // 产物仍落在项目根的 dist/（tauri.conf.json 的 frontendDist 指向 ../dist）。
    outDir: path.join(projectRoot, "dist"),
    emptyOutDir: true,
  },
  css: {
    // 原先的根目录 postcss.config.js 收敛到这里，顺带把 tailwind 配置路径写死，
    // 避免插件在 cwd 找不到 tailwind.config.ts 时静默退化成默认主题。
    postcss: {
      plugins: [
        tailwindcss({ config: path.join(__dirname, "tailwind.config.ts") }),
        autoprefixer(),
        stripBundledWotcFonts(),
      ],
    },
  },
});
