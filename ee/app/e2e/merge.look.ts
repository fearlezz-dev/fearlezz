// Merging from a work's page: who gets the button, what it sends, and how the page follows GitHub.

import { expect, test } from "@playwright/test";
import type { Snapshot } from "../src/proof";
import { serve, settled, show } from "./host";
import { READER, SIGNED_OUT, WORK, WORK_PATH, draftAfterLocalWorld, draftWorld, drafted, mergeAfterLocalWorld, mergeWorld, reviewed } from "./states";

test("merge asks the host once, and the page follows what GitHub says", async ({ page }) => {
  const asked: string[] = [];
  const socket = await serve(page, mergeWorld({ kind: "ready" }));
  let answer = { status: 202, json: {} as object };
  await page.route("**/api/v2/runs/*/merge", (route) => {
    asked.push(`${route.request().method()} ${new URL(route.request().url()).pathname}`);
    return route.fulfill(answer);
  });
  await page.goto(WORK_PATH);
  await settled(page, false);
  await page.getByRole("button", { name: "Merge" }).click();
  await expect.poll(() => asked).toEqual(["POST /api/v2/runs/r2/merge"]);
  socket.send(reviewed(41, { kind: "asked" }));
  await expect(page.locator("[data-merging]")).toBeVisible();
  await expect(page.locator("[data-merge]")).toHaveCount(0);

  // GitHub would not: the page says why and offers it again, and what the host refuses shows.
  socket.send(reviewed(42, { kind: "refused", why: "GitHub would not merge it: a check is missing." }));
  await expect(page.getByText("a check is missing")).toBeVisible();
  answer = { status: 409, json: { error: "the branch moved since this proof" } };
  await page.getByRole("button", { name: "Try again" }).click();
  await expect(page.getByRole("alert")).toContainText("the branch moved since this proof");
  expect(asked).toHaveLength(2);

  socket.send(reviewed(43, { kind: "merged" }));
  socket.send({ kind: "work", seq: 44, change: { kind: "closed", closed: true } });
  await expect(page.locator("[data-merging=merged]")).toContainText("GitHub merged 8f3c2a1");
});

test("only who may merge gets the button, and only while the pull request is open", async ({ page }) => {
  for (const viewer of [READER, SIGNED_OUT]) {
    await show(page, WORK_PATH, mergeWorld({ kind: "ready" }, viewer));
    await expect(page.getByText("Every check passed", { exact: false }).first()).toBeVisible();
    await expect(page.locator("[data-merge]")).toHaveCount(0);
  }
  await show(page, WORK_PATH, WORK.proved!.world);
  await expect(page.locator("[data-merge]")).toHaveCount(0);
  const socket = await serve(page, mergeWorld({ kind: "ready" }));
  await page.goto(WORK_PATH);
  await settled(page, false);
  await expect(page.locator("[data-merge]")).toHaveCount(1);
  socket.send({ kind: "work", seq: 41, change: { kind: "closed", closed: true } });
  await expect(page.locator("[data-merge]")).toHaveCount(0);
});

test("a newer local run never hides the merge, which is asked on the CI run", async ({ page }) => {
  const asked: string[] = [];
  await serve(page, mergeAfterLocalWorld());
  await page.route("**/api/v2/runs/*/merge", (route) => {
    asked.push(new URL(route.request().url()).pathname);
    return route.fulfill({ status: 202, json: {} });
  });
  await page.goto(WORK_PATH);
  await settled(page, false);
  await page.getByRole("button", { name: "Merge" }).click();
  await expect.poll(() => asked).toEqual(["/api/v2/runs/r2/merge"]);
});

test("a draft says so instead of offering the merge, until it is ready for review", async ({ page }) => {
  for (const viewer of [READER, SIGNED_OUT]) {
    await show(page, WORK_PATH, draftWorld(viewer));
    await expect(page.locator("[data-draft-held]")).toContainText("Still a draft");
    await expect(page.locator("[data-merge]")).toHaveCount(0);
  }
  const socket = await serve(page, draftWorld());
  await page.goto(WORK_PATH);
  await settled(page, false);
  const held = page.locator("[data-draft-held]");
  await expect(held).toContainText("Still a draft");
  await expect(held.getByRole("link", { name: "Open on GitHub" })).toBeVisible();
  await expect(page.locator("[data-merge]")).toHaveCount(0);

  // Marked ready on GitHub, with nothing pushed, then a draft again.
  socket.send(reviewed(41, { kind: "ready" }));
  await expect(page.locator("[data-merge]")).toHaveCount(1);
  await expect(held).toHaveCount(0);
  socket.send(drafted(42));
  await expect(held).toBeVisible();
  await expect(page.locator("[data-merge]")).toHaveCount(0);
  socket.send({ kind: "work", seq: 43, change: { kind: "closed", closed: true } });
  await expect(held).toHaveCount(0);
});

test("a draft never hides how a run of another commit went", async ({ page }) => {
  await show(page, WORK_PATH, draftAfterLocalWorld());
  await expect(page.locator("[data-now]")).toHaveAttribute("data-now", "local");
  await expect(page.locator("[data-now] [data-unproven]")).toBeVisible();
  await expect(page.locator("[data-draft-held]")).toHaveCount(0);
});

test("a merge that was withdrawn says so and why, beside what waits now, until the page hears it was asked again", async ({ page }) => {
  const why = "The merge asked for at 8f3c2a1 was withdrawn: 1 picture waits for a look at 8f3c2a1. Once it is ready to merge, ask again.";
  for (const world of [WORK["waits-for-you"]!.world, mergeWorld({ kind: "ready" })]) {
    const live = structuredClone(world.live) as { kind: "snapshot" } & Snapshot;
    live.review!.merge_withdrawn = why;
    const socket = await serve(page, { ...world, live });
    await page.goto(WORK_PATH);
    await settled(page, false);
    await expect(page.locator("[data-merge-withdrawn]")).toHaveText(why);
    // Work whose pull request closed asks for no merge.
    socket.send({ kind: "work", seq: 41, change: { kind: "closed", closed: true } });
    await expect(page.locator("[data-merge-withdrawn]")).toHaveCount(0);
  }
  const socket = await serve(page, mergeWorld({ kind: "ready" }));
  await page.goto(WORK_PATH);
  await settled(page, false);
  socket.send(reviewed(41, { kind: "asked" }));
  await expect(page.locator("[data-merging]")).toBeVisible();
  await expect(page.locator("[data-merge-withdrawn]")).toHaveCount(0);
});
