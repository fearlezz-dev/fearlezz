// The page behind `say ask --show`, driven in a browser as a person uses it: `asks-page` in
// fearlezz.toml. The real gate serves it, from the binary the check builds first; what it shows
// is made up by the tests (gate.ts, picture.ts).
import { availableParallelism } from "node:os";
import { defineConfig } from "@playwright/test";
import { opensPages, ownNetwork } from "./network";

// Before anything starts, so the gates, the apps they show and every browser are on it.
if (opensPages(process.argv.slice(2))) ownNetwork();

const out = process.env.FEARLEZZ_OUT;
const phone = { isMobile: true, hasTouch: true, deviceScaleFactor: 2 };

export default defineConfig({
  testDir: ".",
  testMatch: "*.spec.ts",
  fullyParallel: true,
  forbidOnly: true,
  // The page asks every three seconds for the next question, and one test asks five. "Sent" is
  // said once the app is drawn, which the page gives 20 seconds.
  timeout: 90_000,
  expect: { timeout: 25_000 },
  workers: Math.max(1, Math.floor(availableParallelism() / 2)),
  // The full Chromium in its headless mode, which nixpkgs ships. Each tile drawn whole and text
  // smoothed in grey, so the same page gives the same pixels each time.
  use: {
    channel: "chromium",
    reducedMotion: "reduce",
    launchOptions: { args: ["--disable-partial-raster", "--disable-lcd-text"] },
  },
  projects: [
    { name: "desktop", use: { viewport: { width: 1280, height: 800 } } },
    { name: "phone", use: { ...phone, viewport: { width: 390, height: 844 } } },
    { name: "small", use: { ...phone, viewport: { width: 320, height: 568 } } },
  ],
  outputDir: out ? `${out}/results` : "results",
  reporter: out ? [["line"], ["junit", { outputFile: `${out}/junit.xml` }]] : "line",
});
