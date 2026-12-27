// The host's pages in every state worth seeing, as stills: `ee-page-look` in fearlezz.toml.
// Fearlezz compares each still with the same test on the base commit, so there are no golden
// files; Playwright only writes the pictures. Each run gets a free port in FEARLEZZ_PORT, so
// two worktrees, or a worktree and its base, never collide.
import { availableParallelism } from "node:os";
import { defineConfig, devices } from "@playwright/test";
import { buildCompare } from "./compare";
import { opensPages, ownNetwork } from "../../crates/fearlezz/e2e/network";

// Before anything starts, so the page's server and every browser are on it. The comparison is built
// first, since cargo may have to fetch what it needs.
if (!process.versions.bun && opensPages(process.argv.slice(2))) ownNetwork(buildCompare);

const port = Number(process.env.FEARLEZZ_PORT ?? 5174);
const out = process.env.FEARLEZZ_OUT;

export default defineConfig({
  testDir: "e2e",
  testMatch: "*.look.ts",
  globalTeardown: "./e2e/gather.ts",
  fullyParallel: true,
  forbidOnly: true,
  // Playwright's own default is half of the machine's processors, also when a quota lets this run
  // use only a few of them. Too many browsers then share those few, and tests run out of time.
  workers: Math.max(1, Math.floor(availableParallelism() / 2)),
  webServer: {
    command: `vite --port ${port} --strictPort`,
    url: `http://localhost:${port}`,
    reuseExistingServer: false,
    // The dev server builds the page's comparison to wasm first (vite.config.ts), which takes a
    // few minutes on a cold cache.
    timeout: 600_000,
  },
  // The full Chromium in its headless mode: nixpkgs ships it, not Playwright's headless shell.
  // Stills are shown without motion (the page keeps all of it behind prefers-reduced-motion), so
  // a still never catches a fade or the page's entry halfway; films turn motion back on.
  // Chromium draws a changed part of a tile into what the tile held before, so after a theme
  // change or a click the shading of a stroke depended on the order the parts were drawn in, and a
  // still differed from run to run. Each tile drawn whole is the same picture every time.
  // Text is smoothed in grey everywhere: whether a machine smooths it in colour depends on its
  // font settings, so the same page would give other pictures in CI than here.
  use: {
    baseURL: `http://localhost:${port}`,
    channel: "chromium",
    reducedMotion: "reduce",
    launchOptions: { args: ["--disable-partial-raster", "--disable-lcd-text"] },
  },
  expect: { toHaveScreenshot: { animations: "disabled", caret: "hide" } },
  projects: [
    { name: "desktop", use: { ...devices["Desktop Chrome"], viewport: { width: 1440, height: 900 } } },
    { name: "mobile", use: { ...devices["Pixel 7"], defaultBrowserType: "chromium" } },
  ],
  // A still is `<project>/<screen>/<theme>`, such as `desktop/work/waits-for-you/dark`, which
  // the proof host groups by screen, viewport and theme.
  ...(out
    ? {
        snapshotPathTemplate: `${out}/stills/{projectName}/{arg}{ext}`,
        outputDir: `${out}/results`,
        reporter: [["line"], ["junit", { outputFile: `${out}/junit.xml` }]],
      }
    : { snapshotPathTemplate: "e2e/stills/{projectName}/{arg}{ext}", outputDir: "e2e/results" }),
});
