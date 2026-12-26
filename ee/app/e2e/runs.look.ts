// A work's runs, and what waits in them: every picture that waits for a look is listed with the way
// to it whichever run the page shows, a run another took the place of steps back, and a head that
// conflicts with its base says so beside the approval it keeps.

import { type Page, expect, test } from "@playwright/test";
import type { Snapshot } from "../src/proof";
import { onScreen, show } from "./host";
import { REPOSITORY_CONFLICTS, REPOSITORY_PATH, SHARE_PATH, WORK, WORK_PATH } from "./states";

const row = (page: Page, id: string) => page.locator(`[data-run="${id}"]`);
const lists = (page: Page) => page.locator("[data-looks-of]");
const onStage = (page: Page) => page.locator("[data-review] [data-picture][aria-current='true']").first();

test("every run with pictures to look at is listed, though the page shows a local run", async ({ page }) => {
  await show(page, WORK_PATH, WORK["looks-in-runs"]!.world);
  await expect(row(page, "l1")).toHaveAttribute("data-shown", "true");
  await expect(lists(page)).toHaveCount(2);
  await expect(page.locator("[data-looks-of='r5']")).toContainText("2 to look at");
  await expect(page.locator("[data-looks-of='r4']")).toContainText("7 to look at");
  // The runs say the same, and only those that hold them: not the local run, nor the stopped one.
  await expect(row(page, "r5").locator("[data-run-looks='2']")).toBeVisible();
  await expect(row(page, "r4").locator("[data-run-looks='7']")).toBeVisible();
  await expect(page.locator("[data-run-looks]")).toHaveCount(2);
});

test("an earlier head's run never says its own pictures wait, beside those that do", async ({ page }) => {
  const world = structuredClone(WORK["looks-in-runs"]!.world);
  const { runs } = world.live as Snapshot;
  // The head before changed pictures too, which nobody is asked about any more.
  runs.find((r) => r.id === "l0")!.source = runs.find((r) => r.id === "r0")!.source;
  runs.find((r) => r.id === "l0")!.checks = structuredClone(runs.find((r) => r.id === "r4")!.checks);
  await show(page, WORK_PATH, world);
  await page.locator("[data-earlier]").click();
  await row(page, "l0").getByRole("button").click();
  await expect(row(page, "l0")).toHaveAttribute("data-shown", "true");
  await expect(page.locator("[data-now]")).toHaveAttribute("data-now", "calm");
  await expect(page.getByText("Waits for you", { exact: true })).toHaveCount(1);
  await expect(page.locator("[data-now]")).toContainText("9 pictures to look at, in 2 runs.");
  await expect(page.locator("[data-open-review]")).toBeVisible();
});

test("a listed run opens the review on its own first picture, and what was said leaves the list", async ({ page }) => {
  await show(page, WORK_PATH, WORK["looks-in-runs"]!.world);
  await page.locator("[data-looks-of='r5']").click();
  await expect(page.locator("[data-review]")).toBeVisible();
  await expect(onStage(page)).toHaveAttribute("data-picture", "docs-look/guide/desktop/light.png");
  await onScreen(page);
  await page.keyboard.press("y");
  await page.keyboard.press("Escape");
  await expect(row(page, "r5")).toHaveAttribute("data-shown", "true");
  await expect(row(page, "r5").locator("[data-run-looks]")).toHaveAttribute("data-run-looks", "1");
  await expect(page.locator("[data-looks-of='r5']")).toContainText("1 to look at");
});

test("a run's row opens its review with the keyboard alone", async ({ page }) => {
  await show(page, WORK_PATH, WORK["looks-in-runs"]!.world);
  const review = row(page, "r4").getByRole("button", { name: /^Review the 7 to look at/ });
  await review.focus();
  await page.keyboard.press("Enter");
  await expect(onStage(page)).toHaveAttribute("data-picture", /^ee-page-look\//);
  await page.keyboard.press("Escape");
  await expect(row(page, "r4")).toHaveAttribute("data-shown", "true");
});

test("a run another took the place of steps back, and is read and picked as any other", async ({ page }) => {
  await show(page, WORK_PATH, WORK["looks-in-runs"]!.world);
  const replaced = page.locator("[data-replaced]");
  expect(await replaced.evaluateAll((all) => all.map((r) => (r as HTMLElement).dataset.run))).toEqual(["l1", "r3", "l0", "r0"]);
  // Of those, the ones of the head before are folded, and unfold in place.
  await expect(row(page, "r0")).toBeHidden();
  await expect(page.locator("[data-earlier]")).toContainText("2 earlier runs");
  await page.locator("[data-earlier]").click();
  await expect(row(page, "r0")).toBeVisible();
  // Its words still read well on the sheet, in both themes, once the page took the theme.
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme });
    const ratio = () => row(page, "r3").locator(".wk-job b").evaluate((e) => {
      const lum = (c: string) => {
        const [r, g, b] = (c.match(/[\d.]+/g) ?? []).slice(0, 3).map((v) => (Number(v) / 255 <= 0.03928 ? Number(v) / 255 / 12.92 : ((Number(v) / 255 + 0.055) / 1.055) ** 2.4));
        return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
      };
      const probe = document.createElement("i");
      probe.style.color = "var(--sheet)";
      e.appendChild(probe);
      const [a, b] = [lum(getComputedStyle(e).color), lum(getComputedStyle(probe).color)].sort((m, n) => n - m);
      probe.remove();
      return (a! + 0.05) / (b! + 0.05);
    });
    await expect.poll(ratio, { message: `its name on the sheet, ${colorScheme}` }).toBeGreaterThanOrEqual(4.5);
  }
  await row(page, "r3").getByRole("button").focus();
  await page.keyboard.press("Enter");
  await expect(row(page, "r3")).toHaveAttribute("data-shown", "true");
});

test("while a leg still proves, the pictures of the other are there to look at", async ({ page }) => {
  await show(page, WORK_PATH, WORK["looks-while-proving"]!.world);
  await expect(row(page, "r3")).toHaveClass(/is-running/);
  await expect(page.locator("[data-replaced]")).toHaveCount(1);
  await expect(row(page, "r2").locator("[data-run-looks='7']")).toBeVisible();
});

test("an approved head that conflicts with its base says both", async ({ page }) => {
  await show(page, WORK_PATH, WORK["approved-conflict"]!.world);
  await expect(page.locator("[data-conflict='main']")).toContainText("Conflicts with main.");
  await expect(page.locator("[data-conflict='main']")).toContainText("stands");
  await expect(page.locator("[data-conflict-mark]")).toHaveText("conflicts with main");
  await expect(page.locator("[data-standing='ok']").first()).toBeVisible();
});

test("a repository's row says a conflict beside where the work stands", async ({ page }) => {
  await show(page, REPOSITORY_PATH, REPOSITORY_CONFLICTS);
  const passed = page.locator('[data-section="work"] [data-work="feat/approved"]');
  await expect(passed).toContainText("passed");
  await expect(passed.locator("[data-conflict='main']")).toHaveText("conflicts with main");
  // One no CI ran for has the conflict as its word, once.
  const unproven = page.locator('[data-section="work"] [data-work="feat/share-links"]');
  await expect(unproven).toContainText("merge conflict with main");
  await expect(unproven.locator("[data-conflict]")).toHaveCount(0);
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme });
    await expect(page).toHaveScreenshot(["repository", "conflicts", `${colorScheme}.png`]);
  }
});

test("what the proof does not show is said once, whichever run of a split proof is picked", async ({ page }) => {
  await show(page, WORK_PATH, WORK["proof-limits"]!.world);
  const limits = page.getByRole("region", { name: "What this proof does not show" });
  for (const id of ["r4", "r3", "r2"]) {
    await row(page, id).click();
    await expect(row(page, id)).toHaveAttribute("data-shown", "true");
    await expect(limits).toHaveCount(1);
    await expect(limits.getByRole("listitem")).toHaveCount(3);
  }
  await expect(limits.getByRole("listitem").first()).toContainText("No test shows the new behavior.");
  await expect(limits.getByRole("listitem").first()).toContainText("To show it: add a test that runs on the base commit and fails there.");
  // A run stored without any, of an earlier round, says nothing.
  await page.locator("[data-earlier]").click();
  await page.locator("[data-run='r0']").click();
  await expect(limits).toHaveCount(0);
});

test("through a share link the same is said, with nothing to press", async ({ page }) => {
  const world = structuredClone(WORK["proof-limits"]!.world);
  delete world.viewer;
  await show(page, SHARE_PATH, world);
  const limits = page.getByRole("region", { name: "What this proof does not show" });
  await expect(limits.getByRole("listitem")).toHaveCount(3);
  await expect(limits.locator("button, a, input")).toHaveCount(0);
});

test("a stopped run says how to get its proof, not that notes wait", async ({ page }) => {
  const world = structuredClone(WORK.proved!.world);
  const live = world.live as Snapshot;
  live.runs = [{ ...live.runs[0]!, state: "cancelled" }];
  delete live.review;
  await show(page, WORK_PATH, world);
  await expect(page.locator("[data-next]")).toHaveText("Run its job on GitHub again, or push again.");
});
