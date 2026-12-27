// The page tests run where playwright.config.ts put them (crates/fearlezz/e2e/network.ts): on a
// network of their own, or on the machine's when it allows none, which is then said. Never on the
// machine's without a word.
import { networkInterfaces } from "node:os";
import { expect, test } from "@playwright/test";

test("on Linux the page tests settled which network they run on, and their own has only loopback", async () => {
  if (process.platform !== "linux") return expect(process.env.FEARLEZZ_PAGES_NETWORK).toBeUndefined();
  expect(["own", "shared"]).toContain(process.env.FEARLEZZ_PAGES_NETWORK);
  if (process.env.FEARLEZZ_PAGES_NETWORK === "own") expect(Object.keys(networkInterfaces())).toEqual(["lo"]);
});
