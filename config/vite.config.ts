import path from "path";
import react from "@vitejs/plugin-react";
import autoprefixer from "autoprefixer";
import tailwindcss from "tailwindcss";
import { defineConfig } from "vite";

// 本文件住在 config/，项目根是它上一级；所有路径都用绝对路径推导，避免依赖 cwd。
const projectRoot = path.resolve(__dirname, "..");
const srcRoot = path.join(projectRoot, "src");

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
      ],
    },
  },
});
