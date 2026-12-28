// Every page of the proof host in every state worth seeing, light and dark, as stills that
// Fearlezz compares with the base commit's. A still is named `<screen>/<theme>`; the project
// (desktop or mobile) is its viewport.

import { type Page, expect, test } from "@playwright/test";
import type { Snapshot } from "../src/proof";
import { cutOff } from "./fit";
import { connecting, onScreen, openIndex, pick, saidIn, settled, show } from "./host";
import { FONT_FACE, screen } from "./screens";
import { ADMIN, HOME_STATES, LONG_STRIP, NEEDS_STATES, REPOSITORY, REVIEW_PATH, STRIP, UNSTABLE_WORLD, VARIES, WORK, WORK_PATH } from "./states";

const THEMES = ["light", "dark"] as const;

/** Stills of `screen` in each theme: the whole page, or only the window (`fullPage` false) for
 * what covers the window, such as full screen. The whole page is shown from its top: a click
 * may have scrolled it, and a page captured scrolled draws its sticky header where the scroll
 * left it, which the capture's own resizing moves, so it never holds still. */
async function stills(page: Page, screen: string, whole = true) {
  // The review fills the window and never scrolls, so a still of it is the window.
  const fullPage = whole && (await page.locator("[data-review]").count()) === 0;
  if (fullPage) await page.evaluate(() => window.scrollTo(0, 0));
  for (const theme of THEMES) {
    await page.emulateMedia({ colorScheme: theme });
    await expect(page).toHaveScreenshot([...screen.split("/"), `${theme}.png`], { fullPage });
  }
}

/** Grows the picture with its key, once the stage holds still: the pictures are fitted to the
 * window in a few passes a frame or more apart, so a still or a pinch aimed sooner catches the
 * stage on its way, and a pinch aimed there lands beside the picture. */
async function fullScreen(page: Page) {
  await page.keyboard.press("f");
  await page.locator("[data-review][data-grown]").waitFor();
  // Still: its frames in the same place for a few frames in a row.
  await page.evaluate(
    () =>
      new Promise<void>((done) => {
        let last = "";
        let same = 0;
        const look = () => {
          const now = [...document.querySelectorAll("[data-stage] .frame")]
            .map((f) => {
              const r = f.getBoundingClientRect();
              return [r.x, r.y, r.width, r.height].join();
            })
            .join(";");
          same = now === last ? same + 1 : 0;
          last = now;
          if (same >= 5) done();
          else requestAnimationFrame(look);
        };
        look();
      }),
  );
}

// A page whose fonts did not load falls back to the system's, whose letters are wider, so every
// still would show line breaks and cut off names the real page does not have.
test("a page is drawn in its own fonts", async ({ page }) => {
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  const fonts = await page.evaluate(() => [...document.fonts].map((f) => ({ family: f.family.replaceAll('"', ""), status: f.status })));
  expect(fonts.filter((f) => f.status === "error")).toEqual([]);
  expect([...new Set(fonts.filter((f) => f.status === "loaded").map((f) => f.family))].sort()).toEqual([
    "Atkinson Hyperlegible Mono Variable",
    "Atkinson Hyperlegible Next Variable",
  ]);
});

// `document.fonts` knows nothing of a font inside an image, so this draws one as soon as it has
// loaded, as a page does, and looks at what came out.
test("a made up screen is drawn in the font it carries", async ({ page }) => {
  const svg = screen({ accent: "#4f46e5", rows: ["Name", "Email"], banner: "Saved. Your team sees the change now." });
  const drawn = await page.evaluate(
    async ({ svg, bare }) => {
      const load = async (source: string) => {
        const image = new Image();
        image.src = URL.createObjectURL(new Blob([source], { type: "image/svg+xml" }));
        await new Promise((done, failed) => ((image.onload = done), (image.onerror = failed)));
        return image;
      };
      const draw = (image: HTMLImageElement) => {
        const canvas = Object.assign(document.createElement("canvas"), { width: image.width, height: image.height });
        canvas.getContext("2d")!.drawImage(image, 0, 0);
        return canvas.toDataURL();
      };
      const image = await load(svg);
      const first = draw(image);
      await new Promise((done) => setTimeout(done, 500));
      return { first, later: draw(image), without: draw(await load(bare)) };
    },
    { svg, bare: svg.replace(FONT_FACE, "") },
  );
  expect(drawn.first === drawn.later, "the font is there from the first drawing").toBe(true);
  expect(drawn.first === drawn.without, "the font is used").toBe(false);
});

for (const [name, { path, world }] of Object.entries(WORK)) {
  test(`work page: ${name}`, async ({ page }) => {
    await show(page, path ?? WORK_PATH, world);
    await stills(page, `work/${name}`);
  });
}

for (const [name, world] of Object.entries(HOME_STATES)) {
  test(`home page: ${name}`, async ({ page }) => {
    // Signed in, `/` is what needs the person; the list of repositories is at `/repositories`.
    await show(page, world.home === "signed-out" ? "/" : "/repositories", world);
    await stills(page, `home/${name}`);
  });
}

// A still is a function of the page alone: the dark still, taken after the light one as every
// still is, is the page loaded dark. Drawn again only in the parts that changed, as Chromium does
// by default, a tile mixed the light drawing into the shading of the dark strokes, in a way that
// differed from run to run, so the look found pictures changed that no change touched. Each overview
// is drawn three times over, since drawn in part it often still came out the same, and each in a test
// of its own, so a new state never eats into the time the others have.
for (const [name, world] of Object.entries(NEEDS_STATES)) {
  test(`needs page: ${name}, drawn again in another theme, is the page drawn in it at once`, async ({ context }) => {
    const differ: number[] = [];
    for (let round = 1; round <= 3; round++) {
      const page = await context.newPage();
      // Two frames on, then as a still is taken (playwright.config.ts).
      const shot = async () => {
        await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
        return page.screenshot({ fullPage: true, animations: "disabled", caret: "hide", scale: "css" });
      };
      await show(page, "/", world);
      await shot();
      await page.emulateMedia({ colorScheme: "dark" });
      const switched = await shot();
      await page.reload();
      await settled(page, !!world.files, connecting(world));
      if (!switched.equals(await shot())) differ.push(round);
      await page.close();
    }
    expect(differ, "the rounds whose switched page differs from the one loaded dark").toEqual([]);
  });
}

// A work is in a repository: the band marks Repositories as where the page is, and on a phone
// the Repos tab does.
test("work page: the band marks Repositories", async ({ page, isMobile }) => {
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  if (isMobile) await expect(page.locator(".bp-tab[aria-current='page']")).toHaveAttribute("aria-label", "Repositories");
  else await expect(page.locator(".bp-menu-item[aria-current='page']")).toHaveText("Repositories");
  await expect(page.locator("[data-repository]")).toHaveAttribute("href", "/seamlezz/fearlezz");
});

// Nothing on the work page runs past the window's edge in any state, on a phone too, nor with
// sharing open.
for (const [name, { path, world }] of Object.entries(WORK)) {
  test(`work page: ${name} fits the window`, async ({ page }) => {
    await show(page, path ?? WORK_PATH, world);
    await page.evaluate(() => document.fonts.ready);
    expect(await cutOff(page), "nothing runs past the window's edge").toEqual([]);
  });
}

test("work page: sharing fits the window", async ({ page }) => {
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  await page.keyboard.press("s");
  await expect(page.locator("[data-make-share]")).toBeVisible();
  expect(await cutOff(page), "nothing runs past the window's edge").toEqual([]);
});

test("work page: how far looks right reaches", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/profile/desktop/dark.png");
  await settled(page, true);
  await page.keyboard.press("Shift+Y");
  await stills(page, "work/looks-right-menu", false);
});

// Nothing the look reads changed since the dark profile looked right, yet it was recorded
// otherwise: its looks right holds, marked unstable.
test("work page: a looks right held on the same inputs", async ({ page }) => {
  await show(page, REVIEW_PATH, UNSTABLE_WORLD);
  await pick(page, "ee-page-look/profile/desktop/dark.png");
  await expect(page.locator("[data-unstable-note]")).toBeVisible();
  await stills(page, "work/unstable");
});

// The block is longer than what the window shows under the rest.
test("work page: all that its proof does not show", async ({ page }) => {
  await show(page, WORK_PATH, WORK["proof-limits"]!.world);
  await page.locator("[data-unshown] li").last().evaluate((e) => e.scrollIntoView({ block: "end" }));
  await stills(page, "work/proof-limits-all", false);
});

test("work page: all that was asked", async ({ page }) => {
  await show(page, WORK_PATH, WORK.asked!.world);
  await page.locator("[data-asked] li").last().evaluate((e) => e.scrollIntoView({ block: "end" }));
  await stills(page, "work/asked-all", false);
});

test("work page: a weakening's change opened", async ({ page }) => {
  await show(page, WORK_PATH, WORK["weaker-proof"]!.world);
  await page.locator("[data-show-change]").first().click();
  await stills(page, "work/weaker-proof-open");
});

// Each way to compare a changed picture, picked with its key as a person would.
for (const [key, mode] of [["2", "slider"], ["3", "onion"], ["4", "diff"]] as const) {
  test(`work page: a changed picture compared by ${mode}`, async ({ page }) => {
    await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
    await page.keyboard.press(key);
    await settled(page, true);
    await stills(page, `work/compare-${mode}`);
  });
}

test("work page: the text picked", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await pick(page, "ee-page-look/manifests/deployment.yaml");
  await settled(page, true);
  await stills(page, "work/text-picked");
});

// A note made on one variant offered on another of the same screen.
test("work page: a note of another variant", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["needs-change"]!.world);
  await pick(page, "ee-page-look/profile/desktop/dark.png");
  await stills(page, "work/note-elsewhere");
});

test("work page: full screen", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["needs-change"]!.world);
  await fullScreen(page);
  await stills(page, "work/full-screen", false);
});

test("work page: full screen, zoomed in", async ({ page, isMobile }) => {
  await show(page, REVIEW_PATH, WORK["needs-change"]!.world);
  await fullScreen(page);
  if (isMobile) for (const _ of [1, 2, 3]) await page.keyboard.press("+");
  else {
    // Pinched in on the banner the note is about.
    const after = (await page.locator('[data-stage] [data-side="after"]').boundingBox())!;
    await page.mouse.move(after.x + after.width * 0.3, after.y + after.height * 0.16);
    await page.keyboard.down("Control");
    for (const _ of [1, 2, 3]) await page.mouse.wheel(0, -100);
    await page.keyboard.up("Control");
  }
  // The zoom took: three steps of 1.5 with the key, or three notches of the pinch (each e^0.5),
  // so the still never shows the whole picture instead. Motion is off, so the picture is where
  // the zoom puts it at once.
  await expect(page.locator("[data-stage] [data-zoom=fit]")).toHaveText(isMobile ? "338%" : "448%");
  await stills(page, "work/zoomed", false);
});

// The strip of runs above a picture to look again: it opens compared with your look, which the
// page compares itself, so the still waits for that comparison.
test("work page: the strip of runs", async ({ page }) => {
  await show(page, REVIEW_PATH, STRIP.world);
  await expect(page.locator("[data-pair-says]")).toHaveAttribute("data-pair-says", "changed");
  await settled(page, true);
  await stills(page, "work/strip-of-runs");
});

test("work page: a long strip of runs, folded", async ({ page }) => {
  await show(page, REVIEW_PATH, LONG_STRIP);
  await expect(page.locator("[data-pair-says]")).toHaveAttribute("data-pair-says", "changed");
  await settled(page, true);
  await stills(page, "work/strip-of-runs-long");
});

// A film that varies by itself waits for nobody: it is folded away under its own words, and says
// where the base differs from itself and which run showed it.
test("work page: a film that varies by itself", async ({ page }) => {
  await show(page, REVIEW_PATH, VARIES.world);
  await expect(page.locator("[data-stage]")).toHaveAttribute("data-key", STRIP.still);
  await expect(page.locator("[data-varies-note]")).toHaveCount(0);
  await openIndex(page);
  await expect(page.locator("[data-fold-quiet]")).toHaveText("1 screen varies by itself");
  await page.locator("[data-fold-quiet]").click();
  await pick(page, VARIES.film);
  const note = page.locator("[data-varies-note]");
  await expect(note).toContainText("Varies by itself, so it asks for no look. Without this change it already differs from run to run: from 0.8 s to 2 s at x 8 to 488, y 1 to 310.");
  await expect(note.locator("a")).toHaveAttribute("href", `https://github.com/${REPOSITORY}/actions/runs/9120`);
  await expect(page.locator('[data-say="looks_right"]')).toHaveCount(0);
  await settled(page, true);
  await stills(page, "work/varies-by-itself");
});

test("work page: an open note on a film that varies by itself is not folded away", async ({ page }) => {
  const live = structuredClone(VARIES.world.live) as { kind: "snapshot" } & Snapshot;
  const [check, picture] = [live.runs[0]!.checks.find((c) => c.look)!.id, VARIES.film.slice(VARIES.film.indexOf("/") + 1)];
  live.notes = [{ ...(WORK["needs-change"]!.world.live as Snapshot).notes![0]!, check, picture, also: [], run: "r3" }];
  await show(page, REVIEW_PATH, { ...VARIES.world, live });
  await openIndex(page);
  await expect(page.locator(`[data-picture="${VARIES.film}"]`)).toBeVisible();
  await expect(page.locator("[data-fold-quiet]")).toHaveCount(0);
});

// It changed since mara said it looks right, which stays on the page, but nothing asks for that
// look again while the page says it asks for none. The still beside it does ask.
test("work page: a film that varies by itself never says to look again, and keeps your look", async ({ page }) => {
  await show(page, REVIEW_PATH, variesSinceLook());
  await openIndex(page);
  await expect(page.locator(`[data-screen]:has([data-picture="${STRIP.still}"]) [data-again-mark]`)).toHaveText("Look again");
  await page.locator("[data-fold-quiet]").click();
  const film = page.locator(`[data-screen]:has([data-picture="${VARIES.film}"])`);
  await expect(film).toBeVisible();
  await expect(film.locator("[data-again-mark]")).toHaveCount(0);
  await expect(film.locator("[data-again]")).toHaveCount(0);
  await pick(page, VARIES.film);
  await expect(page.locator("[data-varies-note]")).toContainText("it asks for no look");
  await page.keyboard.press("b");
  const since = page.locator(".verdict [data-again]");
  await expect(since).toContainText("said it looks right at");
  await expect(since).not.toContainText("look again");
  await since.locator("[data-compare-look]").click();
  await expect(page.locator("[data-stage]")).toHaveAttribute("data-against", "look");
});

test("work page: a note from before a film that varies by itself changed still says to look again", async ({ page }) => {
  const world = variesSinceLook();
  const live = world.live as { kind: "snapshot" } & Snapshot;
  const [check, picture] = [live.runs[0]!.checks.find((c) => c.look)!.id, VARIES.film.slice(VARIES.film.indexOf("/") + 1)];
  live.notes = [{ ...(WORK["needs-change"]!.world.live as Snapshot).notes![0]!, check, picture, also: [], run: "r2" }];
  await show(page, REVIEW_PATH, world);
  await openIndex(page);
  await expect(page.locator(`[data-screen]:has([data-picture="${VARIES.film}"]) [data-again-mark]`)).toHaveText("Look again");
  await pick(page, VARIES.film);
  await expect(page.locator(".verdict [data-again]")).toContainText("Changed since note 1");
});

// Nobody is asked about it, so nobody else's yes is to take back either: only a person's own.
test("work page: nobody takes back another person's looks right on a film that varies by itself", async ({ page }) => {
  await show(page, REVIEW_PATH, { ...variesSinceLook(), viewer: ADMIN });
  await pickVarying(page);
  await expect(page.locator("[data-varies-note]")).toBeVisible();
  await expect(page.locator("[data-withdraw]")).toHaveCount(0);
});

test("work page: a person takes back their own looks right on a film that varies by itself", async ({ page }) => {
  const taken: unknown[] = [];
  page.on("request", (r) => {
    taken.push(...saidIn(r));
  });
  await show(page, REVIEW_PATH, variesSinceLook());
  await pickVarying(page);
  await expect(page.locator("[data-withdraw]")).toHaveCount(1);
  await page.keyboard.press("u");
  // It says that only their own is meant, so a page that is behind never takes back another's.
  const [check, picture] = [VARIES.film.slice(0, VARIES.film.indexOf("/")), VARIES.film.slice(VARIES.film.indexOf("/") + 1)];
  await expect.poll(() => taken).toEqual([{ check, picture, say: "take_back", own: true }]);
  await expect(page.locator("[data-withdraw]")).toHaveCount(0);
  await expect(page.locator('[data-say="looks_right"]')).toHaveCount(0);
});

// The words take the room a short phone has for the film: it then scrolls under them, never over
// them or under the verdict, which stays in reach.
for (const [width, height] of [[412, 600], [360, 568]] as const) {
  test(`work page: a film that varies by itself keeps clear of its words on a phone of ${width} by ${height}`, async ({ page, isMobile }) => {
    test.skip(!isMobile, "a desk has the room");
    await page.setViewportSize({ width, height });
    await show(page, REVIEW_PATH, variesSinceLook());
    await pickVarying(page);
    await settled(page, true);
    await onScreen(page);
    const box = async (of: string) => (await page.locator(of).filter({ visible: true }).first().boundingBox())!;
    const words = await box("[data-varies-note]");
    expect((await box("figure.plate")).y, "the film starts below its words").toBeGreaterThanOrEqual(words.y + words.height);
    await page.locator(".stage").evaluate((e) => e.scrollTo(0, e.scrollHeight));
    const [film, verdict] = [await box(".plates > .film"), await box(".verdict")];
    expect(film.y + film.height, "its timeline ends above the verdict").toBeLessThanOrEqual(verdict.y);
    expect(verdict.y + verdict.height, "the verdict is in the window").toBeLessThanOrEqual(height);
    await page.locator("[data-withdraw]").click();
    await expect(page.locator("[data-withdraw]")).toHaveCount(0);
  });
}

/** Picks the film that varies by itself, out of its fold. */
async function pickVarying(page: Page): Promise<void> {
  await openIndex(page);
  await page.locator("[data-fold-quiet]").click();
  await pick(page, VARIES.film);
}

/** The strip's pushes and mara's looks, with the newest push's film found to vary by itself. */
function variesSinceLook(): typeof STRIP.world {
  const live = structuredClone(STRIP.world.live) as { kind: "snapshot" } & Snapshot;
  live.runs[0] = structuredClone((VARIES.world.live as Snapshot).runs[0]!);
  return { ...STRIP.world, live };
}

test("work page: the strip of runs in full screen", async ({ page }) => {
  await show(page, REVIEW_PATH, STRIP.world);
  await fullScreen(page);
  await expect(page.locator("[data-pair-says]")).toHaveAttribute("data-pair-says", "changed");
  await settled(page, true);
  await stills(page, "work/strip-of-runs-full-screen", false);
});
