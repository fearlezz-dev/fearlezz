// The landing page's story and a share link's read only page. The story is one sheet that
// becomes each frame of one agent's change as the window scrolls: one headline at a time, every
// motion tied to the scroll and done in the first 80% of its frame, the page snapping onto a
// frame near it, J and K (or the arrows) jumping between frames, and each frame whole without
// motion. A share shows the work page with no way to judge or note, and says once how to review.

import { type Page, expect, test } from "@playwright/test";
import { FRAMES, MOTION, restOf } from "../src/scene";
import { show } from "./host";
import { HOME_STATES, SHARE_PATH, WORK } from "./states";

const THEMES = ["light", "dark"] as const;
const LANDING = HOME_STATES["signed-out"]!;
const STORY = "[data-story]";
const SHEET = "[data-sheet]";
const SIGN_IN = "/login?next=%2F";

/** Scrolls the window to about `p` frames into the story and waits for the page to draw it. With
 * `snap` off the page holds there, as a person's finger would, instead of being nudged onto the
 * nearest frame. It stops on a multiple of 8 points, a whole number of pixels on a phone's 2.625
 * pixels a point, so the same drawing gives the same pixels wherever the window stands. */
async function scrollTo(page: Page, p: number, snap = false) {
  await page.evaluate(
    ([p, snap]) =>
      new Promise<void>((done) => {
        document.documentElement.style.scrollSnapType = snap ? "" : "none";
        const story = document.querySelector<HTMLElement>("[data-story]")!;
        const h = story.querySelector<HTMLElement>("[data-stage]")!.offsetHeight;
        const top = Math.round((story.offsetTop + (p as number) * h) / 8) * 8;
        // The page draws on the frame after the scroll event, so wait for the event, then two
        // frames; a scroll that moves nothing sends no event.
        const drawn = () => requestAnimationFrame(() => requestAnimationFrame(() => done()));
        if (Math.round(window.scrollY) === top) {
          drawn();
          return;
        }
        window.addEventListener("scroll", drawn, { once: true });
        window.scrollTo({ top, behavior: "instant" });
      }),
    [p, snap] as const,
  );
}

/** Where the window would stand at `p` frames into the story. */
const topOf = (page: Page, p: number) =>
  page.evaluate((p) => {
    const story = document.querySelector<HTMLElement>("[data-story]")!;
    return story.offsetTop + p * story.querySelector<HTMLElement>("[data-stage]")!.offsetHeight;
  }, p);

/** The headlines a person can read right now. */
const readable = (page: Page) =>
  page.evaluate(() => [...document.querySelectorAll<HTMLElement>("[data-headline]")].filter((h) => Number(getComputedStyle(h).opacity) > 0.5).map((h) => h.querySelector("h1, h2")?.textContent ?? ""));

const sheet = (page: Page) => page.locator(SHEET).screenshot({ animations: "disabled" });

test.describe("with motion", () => {
  test.use({ reducedMotion: "no-preference" });

  test("the story scrolls the window, one headline at a time, frame by frame", async ({ page }) => {
    await show(page, "/", LANDING);
    const seen: string[] = [];
    for (const [i, frame] of FRAMES.entries()) {
      await scrollTo(page, restOf(i));
      await expect(page.locator(STORY)).toHaveAttribute("data-frame", frame);
      seen.push(...(await readable(page)));
      // The window itself scrolls; nothing inside the page holds its own scroll.
      expect(Math.abs((await page.evaluate(() => window.scrollY)) - (await topOf(page, restOf(i))))).toBeLessThan(5);
    }
    expect(seen).toHaveLength(FRAMES.length);
    expect(new Set(seen).size).toBe(FRAMES.length);
  });

  test("each frame's motion is done by 80% of its scroll, forwards and back", async ({ page }) => {
    await show(page, "/", LANDING);
    for (const i of FRAMES.keys()) {
      await scrollTo(page, i + 0.02);
      const start = await sheet(page);
      await scrollTo(page, i + MOTION);
      const done = await sheet(page);
      await scrollTo(page, i + 0.86);
      expect((await sheet(page)).equals(done)).toBe(true);
      // Something moved on the way, except on the first frame, which starts whole.
      if (i > 0) expect(start.equals(done)).toBe(false);
      // Back again, the drawing comes back the same way.
      await scrollTo(page, i + 0.02);
      expect((await sheet(page)).equals(start)).toBe(true);
    }
  });

  test("two quick presses of J move two frames, even while the first still scrolls", async ({ page }) => {
    await show(page, "/", LANDING);
    await page.keyboard.press("j");
    await page.keyboard.press("j");
    await expect(page.locator(STORY)).toHaveAttribute("data-frame", FRAMES[2]);
    await expect.poll(async () => Math.round(await page.evaluate(() => window.scrollY))).toBe(Math.round(await topOf(page, restOf(2))));
  });

  test("near a frame the page snaps onto it", async ({ page }) => {
    await show(page, "/", LANDING);
    await scrollTo(page, restOf(2) - 0.08, true);
    const rest = await topOf(page, restOf(2));
    await expect.poll(() => page.evaluate(() => window.scrollY)).toBeCloseTo(rest, -1);
  });
});

test("without motion each frame shows whole, and the page still snaps onto it", async ({ page }) => {
  await show(page, "/", LANDING);
  for (const i of FRAMES.keys()) {
    await scrollTo(page, Math.max(0, i - 0.05));
    const early = await sheet(page);
    await scrollTo(page, restOf(i));
    expect((await sheet(page)).equals(early)).toBe(true);
    await expect(page.locator(STORY)).toHaveAttribute("data-frame", FRAMES[i]!);
  }
  await scrollTo(page, restOf(3) - 0.08, true);
  const rest = await topOf(page, restOf(3));
  await expect.poll(() => page.evaluate(() => window.scrollY)).toBeCloseTo(rest, -1);
});

test("J and K, or the arrows, jump between frames", async ({ page }) => {
  await show(page, "/", LANDING);
  const frame = page.locator(STORY);
  await expect(frame).toHaveAttribute("data-frame", FRAMES[0]);
  for (const [key, to] of [["j", 1], ["ArrowDown", 2], ["j", 3], ["k", 2], ["ArrowUp", 1], ["k", 0]] as const) {
    await page.keyboard.press(key);
    await expect(frame).toHaveAttribute("data-frame", FRAMES[to]!);
    await expect.poll(async () => Math.round(await page.evaluate(() => window.scrollY))).toBe(Math.round(await topOf(page, restOf(to))));
  }
});

test("on the last frame the arrow down scrolls on to the foot", async ({ page }) => {
  await show(page, "/", LANDING);
  await scrollTo(page, restOf(FRAMES.length - 1), true);
  const start = await page.evaluate(() => window.scrollY);
  await page.keyboard.press("ArrowDown");
  await expect.poll(() => page.evaluate(() => window.scrollY)).toBeGreaterThan(start + 1);
  const foot = page.locator("footer");
  for (let i = 0; i < 80 && !(await foot.evaluate((f) => f.getBoundingClientRect().top < window.innerHeight)); i++) await page.keyboard.press("ArrowDown");
  await expect(foot).toBeInViewport();
});

test("a screen reader reads the whole story, whatever frame the window stands on", async ({ page }) => {
  await show(page, "/", LANDING);
  for (const i of [0, 3, FRAMES.length - 1]) {
    await scrollTo(page, restOf(i));
    await expect(page.getByRole("heading", { level: 1 })).toHaveCount(1);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(/Know what your agents are doing/);
    for (const words of ["Ask where it stands.", "Every change proves itself.", "See exactly what changed.", "It asks only when it needs you.", "Sign off. It merges."])
      await expect(page.getByRole("heading", { name: words, exact: true }), `frame ${i + 1}: ${words}`).toHaveCount(1);
    // Adding Fearlezz to a repository is always a link away.
    await expect(page.getByRole("link", { name: /Add to a repository/ }).first()).toBeAttached();
    expect(await page.getByRole("link", { name: /Add to a repository/ }).count(), `frame ${i + 1}`).toBeGreaterThanOrEqual(1);
  }
  // The story and how to start are the page's main content, in one landmark.
  await expect(page.getByRole("main")).toHaveCount(1);
  await expect(page.getByRole("main").locator("[data-story]")).toHaveCount(1);
  await expect(page.getByRole("main").locator("[data-setup-line]")).toHaveCount(1);
});

test("resizing across the layout's wrap points sets off no resize loop", async ({ page }) => {
  const loops: string[] = [];
  page.on("console", (m) => {
    if (/ResizeObserver loop/.test(m.text())) loops.push(m.text());
  });
  page.on("pageerror", (e) => {
    if (/ResizeObserver loop/.test(e.message)) loops.push(e.message);
  });
  await page.addInitScript(() =>
    window.addEventListener("error", (e) => {
      if (/ResizeObserver loop/.test(e.message)) console.log(e.message);
    }),
  );
  await show(page, "/", LANDING);
  await scrollTo(page, restOf(1));
  for (const width of [1440, 900, 700, 641, 639, 600, 480, 412, 360, 1200]) {
    await page.setViewportSize({ width, height: 860 });
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  }
  expect(loops).toEqual([]);
});

test("the sheet's words stay readable on a phone", async ({ page }) => {
  await show(page, "/", LANDING);
  // The page first places the sheet under headlines that do not wrap to its width yet, and gives
  // it its size a few frames later, so what counts is the smallest word over frames in a row,
  // read again until the sheet has settled. A sheet without words reads as 0.
  const smallest = () =>
    page.evaluate(async () => {
      const seen: number[] = [];
      while (seen.length < 10) {
        await new Promise(requestAnimationFrame);
        const svg = document.querySelector<SVGSVGElement>("[data-sheet] svg")!;
        const scale = svg.getBoundingClientRect().width / svg.viewBox.baseVal.width;
        const words = [...svg.querySelectorAll("text")].filter((t) => t.textContent?.trim());
        seen.push(words.length ? Math.min(...words.map((t) => Number.parseFloat(getComputedStyle(t).fontSize) * scale)) : 0);
      }
      return Math.min(...seen);
    });
  await expect.poll(smallest).toBeGreaterThanOrEqual(11);
});

test("each headline is centred on a wide screen and left aligned on a phone", async ({ page, isMobile }) => {
  await show(page, "/", LANDING);
  for (const i of FRAMES.keys()) {
    await scrollTo(page, restOf(i));
    const { lefts, centre, width } = await page.evaluate((i) => {
      const head = document.querySelectorAll<HTMLElement>("[data-headline]")[i]!;
      const words = document.createRange();
      words.selectNodeContents(head.querySelector("h1, h2")!);
      const box = words.getBoundingClientRect();
      // Where each line of the headline and its words under it starts.
      // Each line of the headline and its words under it, as the boxes of its text: a line
      // break or a space at a line's end has a box too narrow to read, and a key inside a line
      // splits it into boxes, so a line starts at the leftmost box around its middle.
      const boxes: DOMRect[] = [];
      for (const e of head.querySelectorAll("h1, h2, p")) {
        const text = document.createRange();
        text.selectNodeContents(e);
        boxes.push(...[...text.getClientRects()].filter((r) => r.width > 4));
      }
      const lines: { middle: number; left: number }[] = [];
      for (const r of boxes) {
        const middle = (r.top + r.bottom) / 2;
        const line = lines.find((l) => Math.abs(l.middle - middle) < 10);
        if (line) line.left = Math.min(line.left, r.left);
        else lines.push({ middle, left: r.left });
      }
      const lefts = lines.map((l) => Math.round(l.left));
      return { lefts, centre: box.left + box.width / 2, width: document.querySelector<HTMLElement>("[data-stage]")!.clientWidth };
    }, i);
    if (isMobile) {
      // Every line starts at the gutter; a glyph's own side bearing may add a pixel or two.
      for (const left of lefts) expect(left - 16, `frame ${i + 1}`).toBeGreaterThanOrEqual(0);
      for (const left of lefts) expect(left - 16, `frame ${i + 1}`).toBeLessThan(4);
    } else expect(Math.abs(centre - width / 2), `frame ${i + 1}`).toBeLessThan(2);
  }
});

test("in every frame the sheet's words and marks keep clear of each other", async ({ page }) => {
  await show(page, "/", LANDING);
  const crossings: Record<string, string[]> = {};
  for (const [i, frame] of FRAMES.entries()) {
    await scrollTo(page, restOf(i));
    crossings[frame] = await page.evaluate(() => {
      const svg = document.querySelector<SVGSVGElement>("[data-sheet] svg")!;
      // How much of an element shows: its own opacity times every group's around it.
      // A rule is drawn faint on purpose, so only its groups count for it.
      const shows = (el: Element) => {
        let o = 1;
        for (let e: Element | null = el.classList.contains("l-rule") ? el.parentElement : el; e && e !== svg; e = e.parentElement) o *= Number(getComputedStyle(e).opacity);
        return o > 0.5;
      };
      // A mark is one thing with its words, and so is the stamp: it may cover no words either.
      // The rules between rows count too; the screen on main lies under the change's, cut away
      // at rest.
      const things = [
        ...[...svg.querySelectorAll("text")].filter((t) => !t.closest("[data-mark], [data-stamp], [data-main]")),
        ...svg.querySelectorAll("[data-mark], [data-stamp]"),
        ...svg.querySelectorAll(".l-rule"),
      ].filter(shows);
      const boxes = things.map((t) => ({ what: t.textContent || "rule", box: t.getBoundingClientRect() }));
      const found: string[] = [];
      for (const [k, a] of boxes.entries())
        for (const b of boxes.slice(k + 1))
          if (a.box.left < b.box.right - 1 && b.box.left < a.box.right - 1 && a.box.top < b.box.bottom - 1 && b.box.top < a.box.bottom - 1) found.push(`${a.what} / ${b.what}`);
      return found;
    });
  }
  expect(crossings).toEqual(Object.fromEntries(FRAMES.map((f) => [f, []])));
});

test("each subtitle wraps into lines of more than two words", async ({ page }) => {
  await show(page, "/", LANDING);
  const short: string[] = [];
  for (const i of FRAMES.keys()) {
    await scrollTo(page, restOf(i));
    short.push(
      ...(await page.evaluate((i) => {
        const p = document.querySelectorAll<HTMLElement>("[data-headline]")[i]!.querySelector("p");
        if (!p) return [];
        // Each word's box, grouped into lines by where it sits.
        const lines: { top: number; words: string[] }[] = [];
        const walk = document.createTreeWalker(p, NodeFilter.SHOW_TEXT);
        for (let n = walk.nextNode(); n; n = walk.nextNode()) {
          for (const m of (n.textContent ?? "").matchAll(/\S+/g)) {
            const word = document.createRange();
            word.setStart(n, m.index);
            word.setEnd(n, m.index + m[0].length);
            const top = Math.round(word.getBoundingClientRect().top);
            const line = lines.find((l) => Math.abs(l.top - top) < 8);
            if (line) line.words.push(m[0]);
            else lines.push({ top, words: [m[0]] });
          }
        }
        if (lines.length < 2) return [];
        return lines.filter((l) => l.words.length <= 2).map((l) => `frame ${i + 1}: ${l.words.join(" ")}`);
      }, i)),
    );
  }
  expect(short).toEqual([]);
});

test("every mark keeps room around its words, and a mark on the title strip stays inside it", async ({ page }) => {
  await show(page, "/", LANDING);
  const tight: Record<string, string[]> = {};
  for (const [i, frame] of FRAMES.entries()) {
    await scrollTo(page, restOf(i));
    tight[frame] = await page.evaluate(() => {
      const svg = document.querySelector<SVGSVGElement>("[data-sheet] svg")!;
      const scale = svg.getBoundingClientRect().width / svg.viewBox.baseVal.width;
      const shows = (el: Element) => {
        let o = 1;
        for (let e: Element | null = el; e && e !== svg; e = e.parentElement) o *= Number(getComputedStyle(e).opacity);
        return o > 0.5;
      };
      const strip = svg.querySelector(".l-fill-band")!.getBoundingClientRect();
      const found: string[] = [];
      for (const mark of svg.querySelectorAll("[data-mark]")) {
        if (!shows(mark)) continue;
        const words = mark.querySelector("text")!;
        const t = words.getBoundingClientRect();
        // Its frame: the ground of a strong mark, the corner ticks of a quiet one.
        const ground = (mark.querySelector("[data-ground]") ?? mark.querySelector("path"))!.getBoundingClientRect();
        // Inner room, in the sheet's own units, so a phone keeps the room a wide screen has.
        const room = Math.min(t.left - ground.left, ground.right - t.right) / scale;
        if (room < 6) found.push(`${words.textContent}: ${room.toFixed(1)} inside`);
        // Every stroke of a mark on the title strip stays within the strip's own padding.
        const middle = (t.top + t.bottom) / 2;
        if (middle > strip.top && middle < strip.bottom) {
          const all = [...mark.querySelectorAll("path")].map((e) => e.getBoundingClientRect());
          const right = Math.max(...all.map((b) => b.right));
          const top = Math.min(...all.map((b) => b.top));
          const bottom = Math.max(...all.map((b) => b.bottom));
          if ((strip.right - right) / scale < 16) found.push(`${words.textContent}: ${((strip.right - right) / scale).toFixed(1)} from the strip's end`);
          if ((top - strip.top) / scale < 4 || (strip.bottom - bottom) / scale < 4) found.push(`${words.textContent}: leaves the strip's height`);
        }
      }
      return found;
    });
  }
  expect(tight).toEqual(Object.fromEntries(FRAMES.map((f) => [f, []])));
});

test("the change's pictures are each a small checkout with its Pay bar marked, as different views", async ({ page }) => {
  await show(page, "/", LANDING);
  await scrollTo(page, restOf(FRAMES.indexOf("pictures")));
  const thumbs = await page.evaluate(() =>
    [...document.querySelectorAll("[data-sheet] [data-thumb]")].map((t) => {
      const b = t.querySelector("[data-screen]")!.getBoundingClientRect();
      return {
        shape: b.width > b.height ? "wide" : "tall",
        theme: t.getAttribute("data-thumb"),
        pay: t.querySelectorAll("[data-pay]").length,
        marked: t.querySelectorAll(".l-s-pen").length > 0,
        fields: t.querySelectorAll("[data-field]").length,
      };
    }),
  );
  expect(thumbs).toHaveLength(12);
  for (const t of thumbs) expect(t).toMatchObject({ pay: 1, marked: true });
  for (const t of thumbs) expect(t.fields).toBeGreaterThanOrEqual(2);
  expect(new Set(thumbs.map((t) => t.shape))).toEqual(new Set(["wide", "tall"]));
  expect(new Set(thumbs.map((t) => t.theme))).toEqual(new Set(["light", "dark"]));
});

test("the sheet ends as far under each frame's content as the content starts under its title strip", async ({ page }) => {
  await show(page, "/", LANDING);
  const gaps: Record<string, { top: number; bottom: number }> = {};
  for (const [i, frame] of FRAMES.entries()) {
    await scrollTo(page, restOf(i));
    gaps[frame] = await page.evaluate(() => {
      const svg = document.querySelector<SVGSVGElement>("[data-sheet] svg")!;
      const shows = (el: Element) => {
        let o = 1;
        for (let e: Element | null = el; e && e !== svg; e = e.parentElement) o *= Number(getComputedStyle(e).opacity);
        return o > 0.1;
      };
      const sheet = svg.querySelector(".l-fill-sheet")!.getBoundingClientRect();
      const strip = svg.querySelector(".l-fill-band")!.getBoundingClientRect();
      // What the sheet holds: words, panels and the fills of marks, below the title strip. The
      // stamp is pressed over it and the cutting plane's arrows reach past it, on purpose.
      const boxes = [...svg.querySelectorAll("text, rect, path[class^='l-fill']")]
        .filter((e) => !e.matches(".l-fill-sheet, .l-fill-band") && !e.closest("[data-stamp], [data-plane], clipPath") && shows(e))
        .map((e) => e.getBoundingClientRect())
        .filter((b) => b.height > 0 && b.top >= strip.bottom - 1);
      return {
        top: Math.round(Math.min(...boxes.map((b) => b.top)) - strip.bottom),
        bottom: Math.round(sheet.bottom - Math.max(...boxes.map((b) => b.bottom))),
      };
    });
  }
  for (const [frame, gap] of Object.entries(gaps)) expect.soft(Math.abs(gap.bottom - gap.top), `${frame}: ${JSON.stringify(gap)}`).toBeLessThanOrEqual(2);
  // The stage stays put: only the sheet's bottom moves, never its top.
});

test("once merged nothing needs a person: Merge and Later, the pen frame and its mark give way", async ({ page }) => {
  await show(page, "/", LANDING);
  const shown = () =>
    page.evaluate(() => {
      const svg = document.querySelector<SVGSVGElement>("[data-sheet] svg")!;
      const shows = (el: Element | undefined) => {
        if (!el) return false;
        let o = 1;
        for (let e: Element | null = el; e && e !== svg; e = e.parentElement) o *= Number(getComputedStyle(e).opacity);
        return o > 0.5;
      };
      // The last of the words, which for needs you is the sheet's own mark, after the board's row.
      const at = (words: string) => [...svg.querySelectorAll("text")].filter((t) => t.textContent === words).at(-1);
      const box = (words: string) => at(words)?.getBoundingClientRect() ?? new DOMRect(Number.NaN, Number.NaN);
      // A pencil stroke is drawn when its dash covers it, erased when its offset hides it.
      const frame = [...svg.querySelectorAll("[data-pen-frame] path")].map((p) => Number.parseFloat(getComputedStyle(p).strokeDashoffset));
      return {
        merge: shows(at("Merge")),
        later: shows(at("Later")),
        mergedIntoMain: shows(at("merged into main")),
        needsYou: shows(at("needs you")),
        // How many merged marks show: the outcome is said once.
        mergedMarks: [...svg.querySelectorAll("text")].filter((t) => /merged/.test(t.textContent ?? "") && shows(t)).length,
        frame: frame.length > 0 && frame.every((o) => o < 0.05) ? "drawn" : frame.every((o) => o > 1.05) ? "erased" : "partly",
        // Where the merged mark's words sit against Merge's.
        left: Math.round(box("merged into main").left - box("Merge").left),
        middle: Math.round((box("merged into main").top + box("merged into main").bottom - box("Merge").top - box("Merge").bottom) / 2),
      };
    });
  // Before anything needs a person, no stroke of its pen frame shows.
  for (const frame of FRAMES.slice(0, FRAMES.indexOf("needs"))) {
    await scrollTo(page, restOf(FRAMES.indexOf(frame)));
    expect((await shown()).frame, frame).toBe("erased");
  }
  await scrollTo(page, restOf(FRAMES.indexOf("needs")));
  expect(await shown()).toMatchObject({ merge: true, later: true, mergedIntoMain: false, needsYou: true, mergedMarks: 0, frame: "drawn" });
  await scrollTo(page, restOf(FRAMES.indexOf("merged")));
  const merged = await shown();
  expect(merged).toMatchObject({ merge: false, later: false, mergedIntoMain: true, needsYou: false, mergedMarks: 1, frame: "erased" });
  // Merged into main stands where the buttons stood: in their row, from Merge's left edge.
  expect(Math.abs(merged.middle)).toBeLessThan(4);
  expect(merged.left).toBeLessThan(24);
});

test("the last frame signs in with GitHub on G, and leads to adding Fearlezz to a repository", async ({ page }) => {
  await page.route("**/login**", (route) => route.fulfill({ body: "signing in" }));
  await show(page, "/", LANDING);
  await scrollTo(page, restOf(FRAMES.length - 1));
  const last = page.locator("[data-headline]").last();
  await expect(last.locator("a[data-sign-in]")).toHaveAttribute("href", SIGN_IN);
  await expect(last.locator("a[data-add-repository]")).toHaveAttribute("href", "https://github.com/fearlezz-dev/fearlezz/blob/main/SETUP.md");
  await page.keyboard.press("g");
  await expect(page).toHaveURL((url) => url.pathname === "/login");
});

for (const [i, frame] of FRAMES.entries()) {
  test(`landing: frame ${i + 1}, ${frame}`, async ({ page }) => {
    await show(page, "/", LANDING);
    await scrollTo(page, restOf(i));
    for (const theme of THEMES) {
      await page.emulateMedia({ colorScheme: theme });
      await expect(page).toHaveScreenshot(["landing", `frame-${i + 1}-${frame}`, `${theme}.png`]);
    }
  });
}

test("the landing offers the setup line to copy and a sign in", async ({ page }) => {
  await show(page, "/", LANDING);
  await expect(page.locator("[data-setup-line]")).toHaveValue(/SETUP\.md/);
  await expect(page.locator("[data-copy-setup]")).toHaveAccessibleName(/copy/i);
  await expect(page.locator("a[data-sign-in]").first()).toHaveAttribute("href", "/login?next=%2F");
});

test("a share shows the work page read only, with no way to judge or note", async ({ page }) => {
  const asked: string[] = [];
  page.on("request", (r) => {
    if (r.method() !== "GET") asked.push(r.url());
  });
  await show(page, SHARE_PATH, WORK.shared!.world);
  await expect(page.locator("[data-title]")).toBeVisible();
  await expect(page.locator("[data-pictures]").first()).toBeVisible();
  await expect(page.locator("[data-say], [data-say-more], [data-whole], [data-withdraw], [data-share], [data-accept]")).toHaveCount(0);
  // The keys that judge or note do nothing either.
  await page.keyboard.press("y");
  await page.keyboard.press("n");
  await expect(page.locator("textarea[data-words]")).toHaveCount(0);
  expect(asked).toEqual([]);
});

test("a share says once that it only looks, with a sign in to review", async ({ page }) => {
  await show(page, SHARE_PATH, WORK.shared!.world);
  await expect(page.locator("[data-shared]")).toHaveCount(1);
  await expect(page.locator("[data-shared]")).toContainText("You can look, not review");
  const signIn = page.locator("[data-sign-in]");
  await expect(signIn).toHaveCount(1);
  await expect(signIn).toHaveText("Sign in to review");
  // It leads to the work's own page, where a person with access reviews.
  await expect(signIn).toHaveAttribute("href", `/login?next=${encodeURIComponent("/seamlezz/fearlezz/pull/61")}`);
  await expect(page.getByText("Only views")).toHaveCount(0);
});

test("a share's bar names only Fearlezz and whether it is live, with no way to other pages", async ({ page }) => {
  await show(page, SHARE_PATH, WORK.shared!.world);
  await expect(page.locator("[data-title]")).toBeVisible();
  const band = page.locator(".bp-band");
  await expect(band).toContainText("Fearlezz");
  await expect(band.locator(".bp-live")).toHaveText("Live");
  // No places, no Jump, no tabs along a phone's foot.
  await expect(page.locator("a[href='/'], a[href='/repositories'], a[href='/settings']")).toHaveCount(0);
  await expect(page.locator("[data-jump]")).toHaveCount(0);
  await expect(page.locator(".bp-tabs")).toHaveCount(0);
  // Nor keys in the foot that lead to them.
  const keys = page.locator(".bp-shell-keys");
  await expect(keys).not.toContainText("jump or run");
  await expect(keys).not.toContainText("overview");
  // And `/` opens no palette to jump from.
  await page.keyboard.press("/");
  await expect(page.locator(".bp-palette")).toHaveCount(0);
});
