// Every page of the proof host in every state worth seeing, light and dark, as stills that
// Fearlezz compares with the base commit's. A still is named `<screen>/<theme>`; the project
// (desktop or mobile) is its viewport.

import { type Page, expect, test } from "@playwright/test";
import { NOW, serve, settled, show } from "./host";
import { BOARD_ARRIVAL, BOARD_STATES, HEALTH_STATES, HOME_STATES, LONG_STRIP, LOOKS_STATES, REPOSITORY_PATH, REPOSITORY_STATES, STRIP, UNSTABLE_WORLD, WORK, WORK_PATH } from "./states";

const THEMES = ["light", "dark"] as const;

/** Stills of `screen` in each theme: the whole page, or only the window (`fullPage` false) for
 * what covers the window, such as full screen. The whole page is shown from its top: a click
 * may have scrolled it, and a page captured scrolled draws its sticky header where the scroll
 * left it, which the capture's own resizing moves, so it never holds still. */
async function stills(page: Page, screen: string, fullPage = true) {
  if (fullPage) await page.evaluate(() => window.scrollTo(0, 0));
  for (const theme of THEMES) {
    await page.emulateMedia({ colorScheme: theme });
    await expect(page).toHaveScreenshot([...screen.split("/"), `${theme}.png`], { fullPage });
  }
}

/** Shows the stage in full screen with its key, once the stage holds still: the browser's full
 * screen comes a moment after the key, and then the pictures are fitted to the window in a few
 * passes a frame or more apart (one moves them some 85 pixels down), so a still or a pinch aimed
 * sooner catches the stage on its way, and a pinch aimed there lands beside the picture. */
async function fullScreen(page: Page) {
  await page.keyboard.press("f");
  await page.waitForFunction(() => !document.fullscreenEnabled || document.fullscreenElement !== null);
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

for (const [name, { path, world }] of Object.entries(WORK)) {
  test(`work page: ${name}`, async ({ page }) => {
    await show(page, path ?? WORK_PATH, world);
    await stills(page, `work/${name}`);
  });
}

for (const [name, world] of Object.entries(REPOSITORY_STATES)) {
  test(`repository page: ${name}`, async ({ page }) => {
    await show(page, REPOSITORY_PATH, world);
    await stills(page, `repository/${name}`);
  });
}

for (const [name, world] of Object.entries(HOME_STATES)) {
  test(`home page: ${name}`, async ({ page }) => {
    await show(page, "/", world);
    await stills(page, `home/${name}`);
  });
}

for (const [name, world] of Object.entries(BOARD_STATES)) {
  test(`board page: ${name}`, async ({ page }) => {
    await show(page, "/board", world);
    await stills(page, `board/${name}`);
  });
}

// A session that comes to need the person while the board is open joins the top group live.
test("board page: live arrival", async ({ page }) => {
  const world = BOARD_STATES.mixed!;
  const socket = await serve(page, world);
  await page.goto("/board");
  await settled(page, false);
  socket.send({ kind: "sessions", now: NOW * 1000, sessions: [BOARD_ARRIVAL] });
  const arrived = page.locator('[data-group="needs"] [data-session="arrives"]');
  await expect(arrived).toBeVisible();
  await expect(page.locator("[data-headline]")).toHaveText("4 agents need you");
  await stills(page, "board/live-arrival");
});

// The home page leads a signed in person to their board.
test("the home page leads to the board", async ({ page }) => {
  await show(page, "/", HOME_STATES.calm!);
  await page.locator("[data-board-link]").click();
  await expect(page).toHaveURL((url) => url.pathname === "/board");
});

for (const [name, world] of Object.entries(LOOKS_STATES)) {
  test(`repository page looks: ${name}`, async ({ page }) => {
    await show(page, `${REPOSITORY_PATH}#looks`, world);
    await page.locator(".looks, .empty").first().waitFor();
    await settled(page, name === "pictures");
    await stills(page, `repository/looks/${name}`);
  });
}

for (const [name, world] of Object.entries(HEALTH_STATES)) {
  test(`repository page health: ${name}`, async ({ page }) => {
    await show(page, `${REPOSITORY_PATH}#health`, world);
    await page.locator(".health, .empty").first().waitFor();
    await stills(page, `repository/health/${name}`);
  });
}

// Closed pull requests are folded away until asked for.
test("repository page: closed unfolded", async ({ page }) => {
  await show(page, REPOSITORY_PATH, REPOSITORY_STATES.works!);
  await expect(page.locator('[data-group="closed"] .r-row').first()).toBeHidden();
  await page.getByRole("button", { name: "Closed" }).click();
  await expect(page.locator('[data-group="closed"] .r-row')).toHaveCount(2);
  await stills(page, "repository/closed-unfolded");
});

// Fearlezz in the bar on top leads home, as on most sites.
test("the logo leads to the home page", async ({ page }) => {
  await show(page, REPOSITORY_PATH, REPOSITORY_STATES.works!);
  await page.getByRole("link", { name: "Fearlezz home" }).click();
  await expect(page).toHaveURL((url) => url.pathname === "/");
});

// A swatch sits on its viewport's line, a film's too (whose play mark once took the margin of
// the film clock's class).
test("every swatch sits centred on its viewport's line", async ({ page }) => {
  await show(page, WORK_PATH, WORK["no-before"]!.world);
  const off = await page.evaluate(() =>
    [...document.querySelectorAll(".tile .variants .viewport")].flatMap((v) => {
      const mid = (e: Element) => {
        const r = e.getBoundingClientRect();
        return r.y + r.height / 2;
      };
      const line = v.querySelector(".vp");
      return line ? [...v.querySelectorAll(".variant")].map((s) => Math.abs(mid(s) - mid(line))) : [];
    }),
  );
  expect(off.length).toBeGreaterThan(0);
  expect(Math.max(...off)).toBeLessThan(1);
});

// Every kind of swatch side by side: stills and films, light and dark, desktop and mobile, with
// and without looks right (said here on the desktop viewport).
test("work page: every kind of swatch", async ({ page }) => {
  await show(page, WORK_PATH, WORK["no-before"]!.world);
  await page.locator('.variant[data-picture="ee-page-look/profile/desktop/light.webm"]').click();
  await page.keyboard.down("y");
  await expect(page.locator("[data-say-menu]")).toBeVisible();
  await page.keyboard.up("y");
  await page.keyboard.press("2");
  await page.keyboard.press("y");
  await page.locator('.variant[data-picture="ee-page-look/profile/mobile/dark.png"]').click();
  await settled(page, true);
  const tile = page.locator('[data-screen="ee-page-look/profile"]');
  for (const theme of THEMES) {
    await page.emulateMedia({ colorScheme: theme });
    await expect(tile).toHaveScreenshot(["work", "swatches", `${theme}.png`]);
  }
});

test("work page: a held Y in full screen", async ({ page }) => {
  await show(page, WORK_PATH, WORK["no-before"]!.world);
  await page.locator('.variant[data-picture="ee-page-look/profile/desktop/dark.png"]').click();
  await fullScreen(page);
  await page.keyboard.down("y");
  await expect(page.locator("[data-say-menu]")).toBeVisible();
  await page.keyboard.up("y");
  await page.waitForTimeout(300);
  await stills(page, "work/looks-right-held", false);
});

test("work page: how far looks right reaches", async ({ page }) => {
  await show(page, WORK_PATH, WORK["no-before"]!.world);
  await page.locator('.variant[data-picture="ee-page-look/profile/desktop/dark.png"]').click();
  // The stage keeps the last picture's height until the new one loads, and the menu's button is
  // scrolled to where that height puts it: opened sooner, the page behind it rests elsewhere.
  await page.waitForFunction(() => (document.querySelector(".stage-hold") as HTMLElement).style.minHeight === "");
  await page.locator("[data-say-more]").click();
  await stills(page, "work/looks-right-menu", false);
});

// Nothing the look reads changed since the dark profile looked right, yet it was recorded
// otherwise: its looks right holds, marked unstable.
test("work page: a looks right held on the same inputs", async ({ page }) => {
  await show(page, WORK_PATH, UNSTABLE_WORLD);
  await page.locator('.variant[data-picture="ee-page-look/profile/desktop/dark.png"]').click();
  await expect(page.locator("[data-unstable-note]")).toBeVisible();
  await stills(page, "work/unstable");
});

test("work page: a weakening's change opened", async ({ page }) => {
  await show(page, WORK_PATH, WORK["weaker-proof"]!.world);
  await page.locator("[data-show-change]").first().click();
  await stills(page, "work/weaker-proof-open");
});

// Each way to compare a changed picture, picked with its key as a person would.
for (const [key, mode] of [["2", "slider"], ["3", "onion"], ["4", "diff"]] as const) {
  test(`work page: a changed picture compared by ${mode}`, async ({ page }) => {
    await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
    await page.keyboard.press(key);
    await settled(page, true);
    await stills(page, `work/compare-${mode}`);
  });
}

test("work page: the text picked", async ({ page }) => {
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  await page.locator('[data-picture="ee-page-look/manifests/deployment.yaml"]').click();
  await settled(page, true);
  await stills(page, "work/text-picked");
});

// A note made on one variant offered on another of the same screen.
test("work page: a note of another variant", async ({ page }) => {
  await show(page, WORK_PATH, WORK["needs-change"]!.world);
  await page.locator('[data-picture="ee-page-look/profile/desktop/dark.png"]').click();
  await stills(page, "work/note-elsewhere");
});

test("work page: full screen", async ({ page }) => {
  await show(page, WORK_PATH, WORK["needs-change"]!.world);
  await fullScreen(page);
  await stills(page, "work/full-screen", false);
});

test("work page: full screen, zoomed in", async ({ page, isMobile }) => {
  await show(page, WORK_PATH, WORK["needs-change"]!.world);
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
  await show(page, WORK_PATH, STRIP.world);
  await expect(page.locator("[data-pair-says]")).toHaveAttribute("data-pair-says", "changed");
  await settled(page, true);
  await stills(page, "work/strip-of-runs");
});

test("work page: a long strip of runs, folded", async ({ page }) => {
  await show(page, WORK_PATH, LONG_STRIP);
  await expect(page.locator("[data-pair-says]")).toHaveAttribute("data-pair-says", "changed");
  await settled(page, true);
  await stills(page, "work/strip-of-runs-long");
});

test("work page: the strip of runs in full screen", async ({ page }) => {
  await show(page, WORK_PATH, STRIP.world);
  await fullScreen(page);
  await expect(page.locator("[data-pair-says]")).toHaveAttribute("data-pair-says", "changed");
  await settled(page, true);
  await stills(page, "work/strip-of-runs-full-screen", false);
});
