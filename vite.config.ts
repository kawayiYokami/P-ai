/// <reference types="vitest/config" />
import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
import { resolve } from "node:path";
import { readdir, rename, rm } from "node:fs/promises";

const entryDir = resolve(import.meta.dirname, "src/entries");
const devWebBridgePort = Number(process.env.PAI_WEB_ACCESS_PORT) || 43129;
const devWebBridgeOrigin = `http://127.0.0.1:${devWebBridgePort}`;
// 隔离工作树位于 .pai/.worktree/* 下；若 ignored 里再排除 .pai，会把工作树自身
// 的所有文件一并排除，watcher 收不到变更、HMR 完全失效。
const isIsolatedWorktree = import.meta.dirname.replace(/\\/g, "/").includes("/.pai/.worktree/");
const htmlEntryAliases = new Set([
  "/",
  "/index.html",
  "/chat.html",
  "/file-reader.html",
  "/sidebar.html",
  "/settings.html",
  "/demo.html",
]);

export default defineConfig({
  plugins: [
    vue({
      template: {
        compilerOptions: {
          isCustomElement: (tag) => tag.startsWith("calendar-"),
        },
      },
    }),
    {
      name: "pai-html-entry-rewrite",
      configureServer(server) {
        server.middlewares.use((req, _res, next) => {
          const requestUrl = req.url ?? "/";
          const [pathname, search = ""] = requestUrl.split("?", 2);
          if (!htmlEntryAliases.has(pathname)) {
            next();
            return;
          }

          const normalizedPath = pathname === "/" ? "/index.html" : pathname;
          req.url = `/src/entries${normalizedPath}${search ? `?${search}` : ""}`;
          next();
        });
      },
      async closeBundle() {
        const builtEntryDir = resolve(import.meta.dirname, "dist/src/entries");
        let builtEntries: string[] = [];
        try {
          builtEntries = await readdir(builtEntryDir);
        } catch {
          return;
        }

        await Promise.all(
          builtEntries
            .filter((fileName) => fileName.endsWith(".html"))
            .map((fileName) =>
              rename(
                resolve(builtEntryDir, fileName),
                resolve(import.meta.dirname, "dist", fileName),
              ),
            ),
        );

        await rm(resolve(import.meta.dirname, "dist/src"), { recursive: true, force: true });
      },
    },
  ],
  clearScreen: false,
  build: {
    rollupOptions: {
      input: {
        config: resolve(entryDir, "index.html"),
        chat: resolve(entryDir, "chat.html"),
        fileReader: resolve(entryDir, "file-reader.html"),
        sidebar: resolve(entryDir, "sidebar.html"),
        settings: resolve(entryDir, "settings.html"),
      },
    },
  },
  server: {
    port: 1420,
    strictPort: true,
    // 双栈监听：旧的 tauri dev 窗口可能还指向 localhost（::1），
    // 只绑 IPv4 会让它连不上。绑 "::" 时 IPv4 与 IPv6 都能进。
    host: "::",
    // 开发页面走 Web 宿主模式，通过现有 /chat WebSocket 桥接连接正在运行的 PAI 后端，
    // 让浏览器/LLM 打开 1420 时也能拿到真实数据。端口可用 PAI_WEB_ACCESS_PORT 覆盖。
    proxy: {
      "/chat": {
        target: `ws://127.0.0.1:${devWebBridgePort}`,
        ws: true,
        changeOrigin: true,
        configure(proxy: any) {
          proxy.on("proxyReqWs", (proxyReq: any) => {
            proxyReq.setHeader("origin", devWebBridgeOrigin);
            proxyReq.setHeader("host", `127.0.0.1:${devWebBridgePort}`);
          });
        },
      },
    },
    watch: {
      ignored: [
        "**/.git/**",
        "**/node_modules/**",
        "**/dist/**",
        "**/src-tauri/target/**",
        // target-tests 是 AGENTS.md 约定的临时 Cargo 构建目录，同样属于构建产物。
        // 不排除的话，cargo 在里面改写文件时 watcher 会 lstat 到瞬时消失的 .d 文件，
        // Windows 上直接 UNKNOWN(-4094) 崩溃，整个 dev 实例退出。
        "**/src-tauri/target-tests/**",
        "**/src-tauri/memory/**",
        "**/src-tauri/gen/**",
        "**/src-tauri/icons/**",
        // 在工作树里不排除 .pai（它自身就在 .pai 下）；主仓 dev 仍忽略 .pai 下的工作树与参考项目。
        ...(isIsolatedWorktree ? [] : ["**/.pai/**"]),
        "**/.debug/**",
        "**/.qoder/**",
        "**/temp/**",
        "**/relay_tool_probe/**",
      ],
    },
  },
  test: {
    // .pai/ 下的参考项目快照（第三方组件，独立依赖树）与隔离工作树（旧版本
    // 副本，各自有 pnpm test）不属于主仓测试范围；vitest 默认 include 会全仓
    // 扫描把它们的测试卷进来，导致缺依赖/快照过期类的无关失败。
    exclude: [
      "**/node_modules/**",
      "**/dist/**",
      "**/cypress/**",
      "**/.{idea,git,cache,output,temp}/**",
      "**/{karma,rollup,webpack,vite,vitest,jest,ava,babel,nyc,cypress,tsup,build,eslint,prettier}.config.*",
      "**/.pai/**",
    ],
  },
});
