// What needs you (`/` for a signed in person): the overview's columns of asks, the focus on one
// ask of each kind, acting that moves on and back to an empty overview, and an answer someone
// gave first. Stills are `needs/<state>/<theme>`; the project is the viewport.

import { type Page, expect, test } from "@playwright/test";
import { serve, settled, show } from "./host";
import { BY_HAND, MERGE, NEEDS, QUESTION } from "./track";

const THEMES = ["light", "dark"] as const;

/** What runs past the window's right edge, outside a part meant to scroll sideways: nothing, on
 * any viewport, or a phone cuts it off. Pencil drawings may reach past their boxes. */
function cutOff(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const scrolls = (e: Element | null): boolean => {
      for (let at = e?.parentElement; at; at = at.parentElement) {
        // Only a part that scrolls sideways alone, not the page's region that scrolls down.
        const { overflowX: x, overflowY: y } = getComputedStyle(at);
        if ((x === "auto" || x === "scroll") && y !== "auto" && y !== "scroll" && at.scrollWidth > at.clientWidth) return true;
      }
      return false;
    };
    // A pencil drawing reaches past its box on purpose, so its corners can cross.
    return [...document.querySelectorAll(".bp-shell *:not(svg, svg *)")]
      .filter((e) => e.getBoundingClientRect().width > 0 && e.getBoundingClientRect().right > innerWidth + 0.5 && !scrolls(e))
      .map((e) => `${e.tagName.toLowerCase()}.${[...e.classList].join(".")} ${Math.round(e.getBoundingClientRect().right)}`);
  });
}

async function stills(page: Page, screen: string) {
  await page.evaluate(() => document.fonts.ready);
  expect(await cutOff(page), "nothing runs past the window's edge").toEqual([]);
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  for (const theme of THEMES) {
    await page.emulateMedia({ colorScheme: theme });
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    await expect(page).toHaveScreenshot([...screen.split("/"), `${theme}.png`]);
  }
}

/** Opens the focus on the ask `id` from the overview, as a person would. */
async function focus(page: Page, id: number) {
  await page.locator(`[data-ask="${id}"]`).click();
  await expect(page.locator(`[data-wait="${id}"]`)).toBeVisible();
}

test("the overview has a column per kind, oldest first, and keys move and open", async ({ page }) => {
  await show(page, "/", NEEDS.asks!);
  await expect(page.locator(".ny-col").evaluateAll((cols) => cols.map((c) => (c as HTMLElement).dataset.kind))).resolves.toEqual(["merge", "look", "accept", "question", "by_hand"]);
  await expect(page.locator("[data-kind='look'] [data-ask]").first()).toContainText("Work page pictures");
  await stills(page, "needs/overview");
  await page.keyboard.press("4");
  await expect(page.locator("[data-ask][data-current]")).toContainText("Notifications design");
  await page.keyboard.press("j");
  await expect(page.locator("[data-ask][data-current]")).toContainText("Release 0.10");
  await page.keyboard.press("Enter");
  await expect(page.locator("[data-focus='question']")).toContainText("Tag now or wait for 138?");
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-ask][data-current]")).toContainText("Release 0.10");
});

test("needs: the overview with nothing open says what runs and when you last answered", async ({ page }) => {
  await show(page, "/", NEEDS.empty!);
  await expect(page.getByRole("heading", { name: "Nothing needs you" })).toBeVisible();
  await expect(page.getByText("The last ask was answered 12m ago.")).toBeVisible();
  await stills(page, "needs/empty");
  await page.keyboard.press("b");
  await expect(page).toHaveURL((url) => url.pathname === "/board");
});

test("needs: a merge, decided first, with the agent's last message and the context", async ({ page }) => {
  await show(page, "/", NEEDS.asks!);
  await focus(page, MERGE.id);
  // A work asks, so the message is what the agent on its branch said last.
  await expect(page.locator("[data-message]")).toContainText("Merging needs your OK, since it's a new PR.");
  await expect(page.locator("[data-context]")).toContainText("Host redesign › UX overhaul › u7 settings and admin");
  await expect(page.locator("[data-context]")).toContainText("came from s5 waits and inbox");
  await expect(page.locator("[data-context]")).toContainText("pull 137");
  await stills(page, "needs/focus-merge");
  await page.keyboard.press(" ");
  await expect(page.locator(".ny-happened table")).toContainText("Fixed the 4 notes on pictures.");
  await stills(page, "needs/focus-merge-happened");
});

test("needs: Merge asks the host to squash merge the asked head, a yes to the ask, and moves on", async ({ page }) => {
  await show(page, "/", NEEDS.asks!);
  await focus(page, MERGE.id);
  let opened = 0;
  page.on("popup", () => {
    opened += 1;
  });
  const sent = page.waitForRequest((r) => r.url().endsWith(`/api/track/v1/waits/${MERGE.id}/answer`));
  await page.locator("[data-merge]").click();
  const body = (await sent).postDataJSON();
  expect(body).toMatchObject({ answer: "yes", version: 1 });
  expect(body.key).toMatch(new RegExp(`^${MERGE.id}-1-`));
  // The host merges; nothing opens GitHub, and the focus moves to the next ask.
  await expect(page.locator(`[data-wait="${MERGE.id}"]`)).toHaveCount(0);
  expect(opened).toBe(0);
});

test("needs: a merge GitHub refused says why, and can be asked again", async ({ page }) => {
  await show(page, "/", NEEDS["merge-refused"]!);
  await focus(page, MERGE.id);
  await expect(page.locator("[data-refused]")).toHaveText("GitHub refused it: the base branch requires a review from someone else");
  await expect(page.locator("[data-merge]")).toBeEnabled();
  await stills(page, "needs/focus-merge-refused");
});

test("needs: a question, its own options with keys and the recommended one marked", async ({ page }) => {
  await show(page, "/", NEEDS.asks!);
  await focus(page, QUESTION.id);
  await expect(page.locator("[data-option='2']")).toContainText("Blockers at once, rest batched");
  await expect(page.locator(".ny-option").nth(2)).toContainText("recommended");
  await page.keyboard.press("2");
  await expect(page.locator("[data-option='1']")).toHaveAttribute("aria-checked", "true");
  await stills(page, "needs/focus-answer");
  const sent = page.waitForRequest((r) => r.url().endsWith(`/api/track/v1/waits/${QUESTION.id}/answer`));
  await page.keyboard.press("Enter");
  const body = (await sent).postDataJSON();
  expect(body).toMatchObject({ answer: "option", index: 1, version: 1 });
  expect(body.key).toMatch(new RegExp(`^${QUESTION.id}-1-`));
  // Answered, the focus moves to the next ask in the overview's order.
  await expect(page.locator("[data-focus='question']")).toContainText("Tag now or wait for 138?");
});

test("needs: words of your own go back as the answer", async ({ page }) => {
  await show(page, "/", NEEDS.asks!);
  await focus(page, QUESTION.id);
  const words = page.locator("[data-words]");
  await words.fill("Per ask, but hold them during quiet time");
  const sent = page.waitForRequest((r) => r.url().endsWith(`/api/track/v1/waits/${QUESTION.id}/answer`));
  await words.press("Enter");
  expect((await sent).postDataJSON()).toMatchObject({ answer: "words", words: "Per ask, but hold them during quiet time" });
});

test("needs: by hand and accept say what doing it means", async ({ page }) => {
  await show(page, "/", NEEDS.asks!);
  await focus(page, BY_HAND.id);
  await expect(page.locator("[data-yes]")).toContainText("Done");
  await stills(page, "needs/focus-by-hand");
  await page.keyboard.press("Escape");
  await page.locator("[data-kind='accept'] [data-ask]").click();
  await expect(page.locator("[data-yes]")).toContainText("Accept");
  await stills(page, "needs/focus-accept");
  await page.keyboard.press("Escape");
  await page.locator("[data-kind='look'] [data-ask]").first().click();
  await expect(page.locator("[data-look]")).toHaveAttribute("href", "/seamlezz/fearlezz/pull/141");
  await stills(page, "needs/focus-look");
});

test("needs: a permission prompt is allowed or denied here or in the tool", async ({ page }) => {
  await show(page, "/", NEEDS.permission!);
  await page.locator("[data-ask]").click();
  await stills(page, "needs/focus-permission");
  const sent = page.waitForRequest((r) => r.url().includes("/api/track/v1/waits/"));
  await page.keyboard.press("n");
  expect((await sent).postDataJSON()).toMatchObject({ answer: "no" });
  // The last ask settled: back to the overview, which is now empty.
  await expect(page.getByRole("heading", { name: "Nothing needs you" })).toBeVisible();
});

test("needs: a request for full send is its own ask, allowed or not now", async ({ page }) => {
  await show(page, "/", NEEDS["full-send"]!);
  await expect(page.locator("[data-kind='full_send'] [data-ask]")).toContainText("Allow full send for Release 0.10?");
  await page.locator("[data-kind='full_send'] [data-ask]").click();
  await expect(page.locator("[data-headline]")).toHaveText("Allow full send for Release 0.10?");
  await expect(page.getByText("Everything for this session gets approved by itself")).toBeVisible();
  await stills(page, "needs/focus-full-send");
  const sent = page.waitForRequest((r) => r.url().endsWith("/api/track/v1/full-send"));
  await page.keyboard.press("Enter");
  expect((await sent).postDataJSON()).toEqual({ session: { agent: "codex", id: "release" }, approve: true });
});

test("needs: Later moves on, and acting on every ask ends on an empty overview", async ({ page }) => {
  await show(page, "/", NEEDS["one-ask"]!);
  await page.locator("[data-ask]").click();
  await page.keyboard.press("l");
  // Put off, the only ask returns to the overview, where it still waits.
  await expect(page.locator("[data-ask]")).toHaveCount(1);
  await page.keyboard.press("Enter");
  await page.keyboard.press("1");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "Nothing needs you" })).toBeVisible();
});

test("needs: an answer someone gave first says who and where, and moves on", async ({ page }) => {
  const world = {
    ...NEEDS.asks!,
    track: {
      ...NEEDS.asks!.track,
      answers: {
        [QUESTION.id]: {
          status: 409,
          json: {
            error: "the wait was answered first, by the person in the agent's tool",
            wait: { ...QUESTION, version: 2, closed: { how: "answered", where: "tool", at: Date.now(), answer: "option", index: 0, who: "person" } },
          },
        },
      },
    },
  };
  await serve(page, world);
  await page.goto("/");
  await settled(page, false);
  await focus(page, QUESTION.id);
  await page.keyboard.press("3");
  await page.keyboard.press("Enter");
  await expect(page.locator("[data-conflict]")).toHaveText(
    "“Email per ask, or one digest per hour?” was answered first, by you in Claude Code, so yours was not sent.",
  );
  await expect(page.locator("[data-focus='question']")).toContainText("Tag now or wait for 138?");
  // The next ask starts fresh: nothing picked, and only its own history.
  await expect(page.locator("[data-option][aria-checked='true']")).toHaveCount(0);
  await expect(page.locator("[data-happened]")).toContainText("nothing recorded yet");
  await stills(page, "needs/conflict");
});

test("needs: an ask answered in its tool while in focus says so and moves to the ask after it", async ({ page }) => {
  const host = await serve(page, NEEDS.asks!);
  await page.goto("/");
  await settled(page, false);
  await focus(page, QUESTION.id);
  const closed = { ...QUESTION, version: 2, closed: { how: "answered", where: "tool", at: Date.now(), answer: "option", index: 0, who: "person" } };
  host.send({ kind: "waits", now: Date.now(), waits: [closed] });
  await expect(page.locator("[data-conflict]")).toContainText("was answered first, by you in Claude Code");
  // The ask after it in the order, not the first ask of the overview.
  await expect(page.locator("[data-focus='question']")).toContainText("Tag now or wait for 138?");
});

test("needs: the host's word that your own answer closed the ask, coming before its response, moves on once and quietly", async ({ page }) => {
  const host = await serve(page, NEEDS.asks!);
  // The host tells the live board before it answers the request, as `space.rs` does.
  await page.route(`**/api/track/v1/waits/${QUESTION.id}/answer`, async (route) => {
    const closed = { ...QUESTION, version: 2, closed: { how: "answered", where: "host", at: Date.now(), answer: "option", index: 2, who: "person" } };
    host.send({ kind: "waits", now: Date.now(), waits: [closed] });
    await page.locator("[data-focus='question']", { hasText: "Tag now or wait for 138?" }).waitFor();
    await route.fulfill({ json: { id: QUESTION.id } });
  });
  await page.goto("/");
  await settled(page, false);
  await focus(page, QUESTION.id);
  await page.keyboard.press("3");
  await page.keyboard.press("Enter");
  await expect(page.locator("[data-focus='question']")).toContainText("Tag now or wait for 138?");
  // Its response came after the move, and settles nothing more: the next ask stays in focus.
  await page.waitForTimeout(300);
  await expect(page.locator("[data-focus='question']")).toContainText("Tag now or wait for 138?");
  await expect(page.locator("[data-conflict]")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-ask]", { hasText: "Tag now or wait for 138?" })).toHaveCount(1);
});

test("needs: Esc in the answer's field leaves the field and keeps what was written", async ({ page }) => {
  await show(page, "/", NEEDS["one-ask"]!);
  await page.locator("[data-ask]").click();
  await page.locator("[data-words]").fill("Batch them hourly");
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-words]")).toHaveValue("Batch them hourly");
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-ask]")).toHaveCount(1);
});
