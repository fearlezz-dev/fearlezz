// The landing page and a share link's read only page. The landing is one page that scrolls as any
// page does, one point at a time: what an agent says against what the proof shows, a page before
// and after, a note on a recording and the run after it, what a test proved, which check went,
// then how to start. What the old page loses falls out of it, and the bug one test misses walks
// on until the setup instruction is copied. Its words never wait for motion, and without motion
// nothing does. A share shows the work page with no way to judge or note, and says once how to
// review.

import { type Page, expect, test } from "@playwright/test";
import { show } from "./host";
import { HOME_STATES, SHARE_PATH, WORK } from "./states";

const LANDING = HOME_STATES["signed-out"]!;
const SIGN_IN = "/login?next=%2F";
const SETUP = "https://github.com/fearlezz-dev/fearlezz/blob/main/SETUP.md";
const INSTRUCTION = `Read ${SETUP} and set up Fearlezz in this repository.`;

/** Widths on both sides of each point where the layout changes, and the narrowest phone. */
const WIDTHS = [320, 345, 346, 360, 412, 500, 680, 681, 728, 860, 861, 1000, 1139, 1140, 1300, 1440, 1920];

/** Waits until the page came to rest after a change of size: every stroke and every fallen letter
 * is measured from what is around it, so they follow a few frames later. */
const drawn = (page: Page) =>
  page.evaluate(
    (width) =>
      new Promise<void>((done) => {
        const now = () => `${innerWidth} ${document.documentElement.scrollHeight} ${[...document.querySelectorAll("[data-landing] path")].map((e) => e.getAttribute("d")).join()} ${[...document.querySelectorAll<HTMLElement>(".l-letter")].map((e) => e.style.transform).join()}`;
        let was = "";
        let still = 0;
        const look = () => {
          const is = now();
          still = is === was && innerWidth === width ? still + 1 : 0;
          was = is;
          if (still === 12) done();
          else requestAnimationFrame(look);
        };
        look();
      }),
    page.viewportSize()!.width,
  );

/** Each run of words a person can see, with its box and its size, without what is only
 * there to be read aloud. */
const words = (page: Page) =>
  page.evaluate(() => {
    const found: { text: string; left: number; right: number; top: number; bottom: number; size: number; heaped: boolean }[] = [];
    const walk = document.createTreeWalker(document.querySelector("[data-landing]")!, NodeFilter.SHOW_TEXT);
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      const text = n.textContent?.trim();
      const own = n.parentElement!;
      if (!text || own.closest(".visually-hidden") || getComputedStyle(own).clipPath !== "none") continue;
      const range = document.createRange();
      range.selectNodeContents(n);
      for (const r of range.getClientRects()) {
        if (r.width < 1) continue;
        found.push({ text, left: r.left, right: r.right, top: r.top + scrollY, bottom: r.bottom + scrollY, size: Number.parseFloat(getComputedStyle(own).fontSize), heaped: own.matches(".l-letter") });
      }
    }
    return found;
  });

type Box = { left: number; right: number; top: number; bottom: number };

/** Where each named part stands in the page, whatever is scrolled; null for one that is not shown.
 * One that is only words stands where its letters do, however wide its box is. */
const places = <Name extends string>(page: Page, parts: Record<Name, string>): Promise<Record<Name, Box | null>> =>
  page.evaluate((parts: Record<string, string>) => {
    const found = Object.entries(parts).map(([name, selector]) => {
      const e = document.querySelector(selector);
      const words = document.createRange();
      if (e) words.selectNodeContents(e);
      const r = e && !e.childElementCount && e.textContent ? words.getBoundingClientRect() : e?.getBoundingClientRect();
      return [name, r && r.width > 0 ? { left: r.left, right: r.right, top: r.top + scrollY, bottom: r.bottom + scrollY } : null];
    });
    return Object.fromEntries(found);
  }, parts as Record<string, string>) as Promise<Record<Name, Box | null>>;

/** The same, where every part must be shown. */
async function shown<Name extends string>(page: Page, parts: Record<Name, string>): Promise<Record<Name, Box>> {
  const all = await places(page, parts);
  for (const [name, at] of Object.entries(all)) expect(at, `${name} is shown`).not.toBeNull();
  return all as Record<Name, Box>;
}

test("the page reads in order, with each heading once", async ({ page }) => {
  await show(page, "/", LANDING);
  const headings = await page.getByRole("heading").evaluateAll((all) => all.map((h) => `${h.tagName} ${h.textContent!.replace(/\s+/g, " ").trim()}`));
  expect(headings).toEqual([
    "H1 Your agent says it’s done. Did you get what you asked for?",
    "H2 What would your customer see?",
    "H2 Not right yet? Point at it.",
    "H2 What did the test prove?",
    "H2 Would this still pass yesterday’s checks?",
    "H3 Main branch",
    "H3 This change",
    "H2 Give your agent the checks you already trust.",
    "H3 Give your coding agent this instruction",
  ]);
  await expect(page.getByRole("main")).toHaveCount(1);
  await expect(page.getByRole("banner").getByRole("navigation")).toHaveCount(1);
  await expect(page.getByRole("contentinfo")).toHaveCount(1);
  // It proves work; it does not follow agents.
  await expect(page.locator("[data-landing]")).not.toContainText(/task board|where it stands|what your agents are doing/i);
});

test("each thing the agent says is answered by what the proof shows, said to be an example", async ({ page, isMobile }) => {
  await show(page, "/", LANDING);
  await expect(page.locator("[data-message]").getByRole("listitem")).toHaveText(["The customer’s details are kept.", "The error is easy to spot.", "All tests pass."]);
  const evidence = page.locator("[data-evidence]");
  await expect(evidence).toContainText("An example: what the proof shows");
  await expect(evidence.getByRole("listitem")).toHaveText([
    /^“The customer’s details are kept\.”\s*Shown\s*They are still there/,
    /^“The error is easy to spot\.”\s*Waits for your look\s*That’s for you to say/,
    /^“All tests pass\.”\s*Warning\s*One test was skipped/,
  ]);
  // The three answers do not look the same: a green box, a filled one, a pen box.
  const marks = evidence.locator(".bp-mark");
  await expect(marks.nth(0)).toHaveClass(/bp-mark-normal is-ok/);
  await expect(marks.nth(1)).toHaveClass(/bp-mark-strong is-pen/);
  await expect(marks.nth(2)).toHaveClass(/bp-mark-normal is-pen/);
  const at = await shown(page, { message: "[data-message]", evidence: "[data-evidence]" });
  if (isMobile) expect(at.message.bottom).toBeLessThanOrEqual(at.evidence.top);
  else expect(at.evidence.bottom, "in the first window").toBeLessThanOrEqual(900);
});

test("the page scrolls as any page does, and no key takes the scroll", async ({ page }) => {
  await show(page, "/", LANDING);
  expect(await page.evaluate(() => getComputedStyle(document.documentElement).scrollSnapType)).toBe("none");
  expect(await page.evaluate(() => [...document.querySelectorAll("[data-landing] *")].filter((e) => ["sticky", "fixed"].includes(getComputedStyle(e).position)).length)).toBe(0);
  for (const key of ["j", "k", "s"]) await page.keyboard.press(key);
  expect(await page.evaluate(() => scrollY)).toBe(0);
  await expect(page).toHaveURL((url) => url.pathname === "/");
  await page.keyboard.press("End");
  await expect(page.locator("footer")).toBeInViewport();
});

test("G signs in, from wherever the page and the focus are", async ({ page }) => {
  await page.route("**/login**", (route) => route.fulfill({ body: "signing in" }));
  const signsIn = async (key: string) => {
    await page.keyboard.press(key);
    await expect(page).toHaveURL((url) => url.pathname + url.search === SIGN_IN);
  };
  await show(page, "/", LANDING);
  // Nothing on the page names the key, so the links tell it to a screen reader.
  for (const link of await page.locator("a[data-sign-in]").all()) await expect(link).toHaveAttribute("aria-keyshortcuts", "G");
  await signsIn("g");
  await show(page, "/", LANDING);
  await page.locator("[data-copy-setup]").focus();
  await signsIn("Shift+G");
});

test("G stays the browser's with another key, and a letter where a person types", async ({ page }) => {
  const asked: string[] = [];
  await page.route("**/login**", (route) => {
    asked.push(route.request().url());
    return route.fulfill({ body: "signing in" });
  });
  await show(page, "/", LANDING);
  // Whether the page took the key from the browser, which it does as it signs in.
  await page.evaluate(() => {
    window.addEventListener("keydown", (e) => {
      if (e.key.toLowerCase() === "g") document.body.dataset.took = `${document.body.dataset.took ?? ""}${e.defaultPrevented ? "yes" : "no"} `;
    });
  });
  for (const key of ["Control+g", "Meta+g", "Alt+g"]) await page.keyboard.press(key);
  // The page has no field of its own; a browser's extension may put one there.
  await page.evaluate(() => document.querySelector("[data-landing]")!.append(document.createElement("input")));
  await page.locator("[data-landing] > input").focus();
  await page.keyboard.press("g");
  await expect(page.locator("[data-landing] > input")).toHaveValue("g");
  await expect(page.locator("body")).toHaveAttribute("data-took", "no no no no ");
  expect(asked).toEqual([]);
  await expect(page).toHaveURL((url) => url.pathname === "/");
});

test("at every width all words are at least 11 pixels, inside the gutters and clear of each other", async ({ page }) => {
  await show(page, "/", LANDING);
  const wrong: string[] = [];
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 860 });
    await drawn(page);
    const all = await words(page);
    for (const w of all) {
      if (w.size < 11) wrong.push(`${width}: "${w.text}" is ${w.size}px`);
      if (!w.heaped && (w.left < 15.5 || w.right > width - 15.5)) wrong.push(`${width}: "${w.text}" runs from ${Math.round(w.left)} to ${Math.round(w.right)}`);
    }
    // The letters that fell out of the old form lie on each other, but on no word.
    for (const [i, a] of all.entries())
      for (const b of all.slice(i + 1).filter((b) => !(a.heaped && b.heaped)))
        // A line's box is taller than its letters, and the headline's lines stand close.
        if (a.text !== b.text && a.left < b.right - 1 && b.left < a.right - 1 && Math.abs(a.top + a.bottom - b.top - b.bottom) / 2 < (a.size + b.size) * 0.4) wrong.push(`${width}: "${a.text}" crosses "${b.text}"`);
    expect(await page.evaluate(() => document.documentElement.scrollWidth), `${width}: nothing scrolls sideways`).toBeLessThanOrEqual(width);
  }
  expect(wrong).toEqual([]);
});

test("no paragraph leaves a word alone on its last line", async ({ page }) => {
  await show(page, "/", LANDING);
  const alone: string[] = [];
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 860 });
    await drawn(page);
    alone.push(
      ...(await page.evaluate((width) => {
        const found: string[] = [];
        for (const p of document.querySelectorAll("[data-landing] p, [data-landing] h2, [data-landing] h3")) {
          if (getComputedStyle(p).clipPath !== "none") continue;
          const lines: { top: number; words: string[] }[] = [];
          const walk = document.createTreeWalker(p, NodeFilter.SHOW_TEXT);
          for (let n = walk.nextNode(); n; n = walk.nextNode())
            for (const m of n.textContent!.matchAll(/\S+/g)) {
              const word = document.createRange();
              word.setStart(n, m.index);
              word.setEnd(n, m.index + m[0].length);
              const top = word.getBoundingClientRect().top;
              const line = lines.find((l) => Math.abs(l.top - top) < 8);
              if (line) line.words.push(m[0]);
              else lines.push({ top, words: [m[0]] });
            }
          if (lines.length > 1 && lines.at(-1)!.words.length < 2) found.push(`${width}: ${p.textContent}`);
        }
        return found;
      }, width)),
    );
  }
  expect(alone).toEqual([]);
});

test("beside each other, an arrow leads from each thing said to what shows it", async ({ page }) => {
  await show(page, "/", LANDING);
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 860 });
    await drawn(page);
    const { says, shows, arrows } = await page.evaluate(() => {
      const of = (s: string) => [...document.querySelectorAll(s)].map((e) => e.getBoundingClientRect()).map((r) => ({ left: r.left, right: r.right, middle: (r.top + r.bottom) / 2, top: r.top, bottom: r.bottom }));
      return { says: of("[data-says]"), shows: of("[data-shows]"), arrows: of(".l-across") };
    });
    if (width <= 860) {
      expect(arrows, `${width}: said above what shows it instead`).toEqual([]);
      await expect(page.locator(".l-quote").first()).toHaveCSS("clip-path", "none");
      continue;
    }
    // Each is drawn once per half, cut where the halves meet.
    expect(arrows, `${width}`).toHaveLength(6);
    for (const [n, arrow] of arrows.entries()) {
      const from = says[Math.floor(n / 2)]!;
      const to = shows[Math.floor(n / 2)]!;
      expect(Math.abs(arrow.left - from.right - 10), `${width}: from the words`).toBeLessThan(5);
      expect(Math.abs(to.left - arrow.right - 16), `${width}: to the picture`).toBeLessThan(5);
      expect(Math.abs(Math.min(arrow.top, arrow.bottom) - Math.min(from.middle, to.middle)), `${width}: level with the upper of the two`).toBeLessThan(5);
      expect(Math.abs(arrow.bottom - Math.max(from.middle, to.middle)), `${width}: level with the lower`).toBeLessThan(5);
    }
  }
});

test("before and after differ only in the customer's details, and both stand there without motion", async ({ page }) => {
  await show(page, "/", LANDING);
  for (const [side, says, reads] of [
    ["before", "Before: details gone", /postcode are gone/],
    ["after", "After: details kept", /postcode are still filled in/],
  ] as const) {
    const figure = page.locator(`.l-side.is-${side}`);
    await expect(figure).toBeVisible();
    await expect(figure.locator("figcaption")).toHaveText(says);
    await expect(figure.locator(".l-shop > p").first()).toHaveText(reads);
  }
  await expect(page.locator(".is-after .l-fields i")).toHaveText(["Robin Vale", "Canal 12", "Utrecht", "3511 AB"]);
  await expect(page.locator(".l-flips")).toBeHidden();
  // Nothing to press where nothing would move.
  await expect(page.locator("button.l-shop-go")).toHaveCount(0);
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 860 });
    await drawn(page);
    const at = await shown(page, { before: ".is-before .l-shop", after: ".is-after .l-shop", gone: ".is-before .l-fields", kept: ".is-after .l-fields" });
    // The same page twice, so nothing but the details moves the eye.
    expect(Math.abs(at.before.bottom - at.before.top - (at.after.bottom - at.after.top)), `${width}: as high`).toBeLessThan(1);
    expect(Math.abs(at.gone.top - at.before.top - (at.kept.top - at.after.top)), `${width}: the details in the same place`).toBeLessThan(1);
    if (width <= 680) expect(at.after.top, `${width}: under each other`).toBeGreaterThan(at.before.bottom);
    else expect(at.after.left, `${width}: beside each other`).toBeGreaterThan(at.before.right);
  }
});

/** The letters of the old form: each one's box, and the form's and its figure's. */
const letters = (page: Page) =>
  page.evaluate(() => {
    const of = (e: Element) => e.getBoundingClientRect();
    const figure = document.querySelector(".is-before")!;
    return { form: of(figure.querySelector(".l-shop")!).bottom, floor: of(figure).bottom, left: of(figure).left, right: of(figure).right, all: [...figure.querySelectorAll(".l-letter")].map(of).map((r) => ({ top: r.top, bottom: r.bottom, left: r.left, right: r.right })) };
  });

test("every letter the old form lost lies under it, on the edge of the next sheet", async ({ page }) => {
  await show(page, "/", LANDING);
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 860 });
    await drawn(page);
    const { form, floor, left, right, all } = await letters(page);
    expect(all).toHaveLength("RobinValeCanal12Utrecht3511AB".length);
    for (const letter of all) {
      expect(letter.top, `${width}: clear of the form`).toBeGreaterThan(form);
      expect((letter.top + letter.bottom) / 2, `${width}: not through the floor`).toBeLessThan(floor);
      expect(letter.left, `${width}`).toBeGreaterThan(left);
      expect(letter.right, `${width}`).toBeLessThan(right);
    }
    expect(floor - Math.max(...all.map((l) => l.bottom)), `${width}: on the floor`).toBeLessThan(8);
    if (width > 680) {
      const at = await shown(page, { figure: ".is-before", next: ".l-point" });
      expect(Math.abs(at.next.top - at.figure.bottom), `${width}: which is the next sheet's edge`).toBeLessThan(1);
    }
  }
});

test("in one run the keyboard covers the button, in the next it does not", async ({ page }) => {
  await show(page, "/", LANDING);
  const film = page.locator("[data-film]");
  await expect(film.locator("figcaption")).toHaveText(["This run", "The next run"]);
  await expect(film.getByRole("img").nth(0)).toHaveAccessibleName(/keyboard covers the Pay button/);
  await expect(film.getByRole("img").nth(1)).toHaveAccessibleName(/stands above the keyboard/);
  // The note leads to a fix and another run, and the last word stays the person's.
  await expect(film).toContainText("It works on a fix, then the checks run again.");
  await expect(film).toContainText("You decide if it’s right.");
  const at = await shown(page, { pay: ".is-now [data-pay]", keys: ".is-now [data-keys]", nextPay: ".is-next [data-pay]", nextKeys: ".is-next [data-keys]" });
  expect(at.pay.bottom - at.keys.top, "more than half of it is covered").toBeGreaterThan((at.pay.bottom - at.pay.top) / 2);
  expect(at.keys.top - at.pay.top, "but some of it shows").toBeGreaterThan(12);
  expect(at.nextPay.bottom).toBeLessThan(at.nextKeys.top);
});

test("the ring holds the covered button, and the arrows run from the note to it, on to the agent and the next run", async ({ page }) => {
  await show(page, "/", LANDING);
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 860 });
    await drawn(page);
    const at = await shown(page, {
      phone: ".is-now .l-phone",
      pay: ".is-now [data-pay]",
      ring: ".l-ring",
      note: "[data-note]",
      got: "[data-got]",
      next: "[data-next]",
      toSpot: ".l-to-spot",
      toAgent: ".l-to-agent",
      toNext: ".l-to-next",
    });
    expect(at.ring.left, `${width}: around the button`).toBeLessThan(at.pay.left);
    expect(at.ring.right, `${width}: around the button`).toBeGreaterThan(at.pay.right);
    expect(at.ring.top, `${width}: around the button`).toBeLessThan(at.pay.top);
    if (width > 680) {
      expect(at.toSpot.left - at.note.right, `${width}: from the words`).toBeGreaterThan(0);
      expect(at.toSpot.left - at.note.right, `${width}: from the words`).toBeLessThan(20);
      expect(Math.abs(at.phone.left - at.toSpot.right - 8), `${width}: to the ring`).toBeLessThan(8);
      expect(Math.abs(at.toAgent.left - at.phone.right - 8), `${width}: from the recording`).toBeLessThan(8);
      expect(at.got.left - at.toAgent.right, `${width}: to the agent`).toBeGreaterThan(0);
      expect(at.got.left - at.toAgent.right, `${width}: to the agent`).toBeLessThan(20);
    } else {
      expect(Math.abs(at.note.top - at.toSpot.bottom - 6), `${width}: from the words`).toBeLessThan(8);
      expect(at.toSpot.top, `${width}: up to the ring`).toBeLessThan(at.ring.bottom);
      expect(Math.abs(at.toAgent.top - at.note.bottom - 10), `${width}: from the note`).toBeLessThan(8);
      expect(Math.abs(at.got.top - at.toAgent.bottom - 12), `${width}: to the agent`).toBeLessThan(8);
    }
    expect(Math.abs(at.toNext.top - at.got.bottom - 11), `${width}: from the agent`).toBeLessThan(8);
    expect(Math.abs(at.next.top - at.toNext.bottom - 9), `${width}: to the next run`).toBeLessThan(8);
  }
});

test("no arrow crosses a word", async ({ page }) => {
  await show(page, "/", LANDING);
  const crossed: string[] = [];
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 860 });
    await drawn(page);
    // Points along each arrow and its head, two pixels apart.
    const arrows = await page.evaluate(() =>
      Object.entries({ claims: ".l-open", note: ".l-film", check: ".l-guards" }).map(([name, over]) => {
        // All that is drawn over the three but the ring, which goes around a button's words.
        const paths = [...document.querySelectorAll<SVGPathElement>(`${over} > .sketch > g:not(.l-ring) > path`)];
        const points = paths.flatMap((path) => {
          const long = path.getTotalLength();
          const to = path.getScreenCTM()!;
          return Array.from({ length: Math.ceil(long / 2) + 1 }, (_, n) => {
            const at = path.getPointAtLength(Math.min(long, n * 2)).matrixTransform(to);
            return { x: at.x, y: at.y + scrollY };
          });
        });
        return { name, points };
      }),
    );
    // On a narrow page the claims have none: what is said stands above what shows it.
    for (const { name, points } of arrows) if (name !== "claims" || width > 860) expect(points.length, `${width}: ${name}`).toBeGreaterThan(20);
    for (const w of await words(page)) {
      // A line's box is taller than its letters, and half of an arrow's 2.6 pixels lies on each side.
      const middle = (w.top + w.bottom) / 2;
      for (const { name, points } of arrows)
        if (points.some((p) => p.x > w.left - 1.3 && p.x < w.right + 1.3 && Math.abs(p.y - middle) < w.size * 0.4 + 1.3)) crossed.push(`${width}: ${name} / "${w.text}"`);
    }
  }
  expect(crossed).toEqual([]);
});

test("an arrow starts from the words of the note also when a narrower font comes in late", async ({ page, isMobile }) => {
  test.skip(isMobile, "there the arrow starts above the note");
  await show(page, "/", LANDING);
  await drawn(page);
  const look = async () => {
    const { note, toSpot } = await shown(page, { note: "[data-note]", toSpot: ".l-to-spot" });
    const around = await page.evaluate(() => ["[data-film]", ".l-note", ".is-now .l-phone", ".is-now [data-pay]", "[data-got]", "[data-next]"].map((s) => document.querySelector<HTMLElement>(s)!).map((e) => [e.offsetWidth, e.offsetHeight]));
    return { words: note.right, arrow: toSpot.left, around };
  };
  const before = await look();
  expect(before.arrow - before.words).toBeGreaterThan(0);
  expect(before.arrow - before.words).toBeLessThan(20);
  await page.evaluate(async () => {
    // The file of the note's own font, wherever the build put it.
    const rules = [...document.styleSheets].flatMap((sheet) => [...sheet.cssRules].map((rule) => ({ rule, from: sheet.href ?? location.href })));
    const { rule, from } = rules.find(({ rule }) => rule instanceof CSSFontFaceRule && rule.style.getPropertyValue("font-family").includes("Drafting Hand"))!;
    const file = new URL(/url\("?([^")]+)/.exec(rule.cssText)![1]!, from).href;
    const late = new FontFace("Late", `url("${file}")`, { sizeAdjust: "90%", weight: "200 800", style: "italic" } as FontFaceDescriptors);
    document.fonts.add(late);
    document.querySelector<HTMLElement>(".l-note")!.style.fontFamily = '"Late", "Drafting Hand"';
    await late.load();
  });
  await drawn(page);
  const after = await look();
  // An arrow that stayed where it was would now start too far from the words, and nothing but the
  // font says that they moved: no part around them changed size.
  expect(before.arrow - after.words).toBeGreaterThan(30);
  expect(after.around).toEqual(before.around);
  expect(after.arrow - after.words).toBeGreaterThan(0);
  expect(after.arrow - after.words).toBeLessThan(20);
});

test("what is written outside the sheet can be read on paper", async ({ page }) => {
  await show(page, "/", LANDING);
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 860 });
    await drawn(page);
    const wrong = await page.evaluate(() => {
      const sheet = document.querySelector(".l-point")!.getBoundingClientRect();
      return [".is-now figcaption", ".is-next figcaption", ".is-next .l-after"].filter((s) => {
        const e = document.querySelector(s)!;
        const r = e.getBoundingClientRect();
        const inside = r.top >= sheet.top && r.bottom <= sheet.bottom;
        const outside = r.bottom <= sheet.top || r.top >= sheet.bottom;
        const dark = getComputedStyle(e).color === "rgb(18, 53, 122)";
        return !(inside && !dark) && !(outside && dark);
      });
    });
    expect(wrong, `${width}`).toEqual([]);
  }
});

test("a test that passes on the old code too is said to miss the bug", async ({ page, isMobile }) => {
  await show(page, "/", LANDING);
  const table = page.getByRole("table");
  if (!isMobile) await expect(table.getByRole("columnheader")).toHaveText(["Test", "Old code", "New code", "What it proves"]);
  const catches = page.locator("[data-test='catches']");
  const misses = page.locator("[data-test='misses']");
  await expect(catches).toHaveText(/^Keeps details after a failed payment\s*Fails\s*Passes\s*Catches the bug$/);
  await expect(misses).toHaveText(/^Opens the checkout\s*Passes\s*Passes\s*Misses the bug$/);
  await expect(catches.locator("[data-sign]")).toHaveCount(2);
  await expect(catches.locator("[data-sign]").first()).toHaveAttribute("data-sign", "no");
  await expect(catches.locator(".bp-mark")).toHaveClass(/is-ok/);
  await expect(misses.locator(".bp-mark")).toHaveClass(/is-pen/);
  // A phone has no head of columns, so each result names its side.
  const named = await catches.locator("td").first().evaluate((e) => getComputedStyle(e, "::before").content);
  expect(named).toBe(isMobile ? '"Old code"' : "none");
});

test("the bug is under a glass at the old code where a test catches it, and walks off past the one that misses it", async ({ page }) => {
  await show(page, "/", LANDING);
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 860 });
    await drawn(page);
    const at = await shown(page, {
      caught: "[data-test='catches'] .l-bug",
      glass: "[data-test='catches'] .l-glass",
      old: "[data-test='catches'] td",
      row: "[data-test='misses']",
      loose: "[data-test='misses'] .l-bug",
      mark: "[data-test='misses'] .bp-mark",
    });
    expect(at.glass.left, `${width}`).toBeLessThan(at.caught.left);
    expect(at.glass.right, `${width}`).toBeGreaterThan(at.caught.right - 6);
    expect(at.caught.left, `${width}: at the old code`).toBeGreaterThan(at.old.left);
    expect(at.caught.right, `${width}: at the old code`).toBeLessThan(at.old.right);
    expect(at.loose.right, `${width}: past the result`).toBeGreaterThan(at.mark.right);
    expect(at.loose.right, `${width}: on its way off the page`).toBeGreaterThan(at.row.right);
    expect(at.loose.right, `${width}: but still to be seen`).toBeLessThanOrEqual(width);
  }
  await expect(page.locator("[data-test='catches'] .l-glass")).toHaveCSS("opacity", "1");
  await expect(page.locator("[data-test='misses'] .l-glass")).toHaveCSS("opacity", "0");
});

test("a skipped test is a warning, and a required check that was removed needs approval", async ({ page }) => {
  await show(page, "/", LANDING);
  await expect(page.locator("[data-list='main']").getByRole("listitem")).toHaveText(["Types", "Retry test", "Phone check"]);
  const skipped = page.locator("[data-gap='skipped']");
  const removed = page.locator("[data-gap='removed']");
  await expect(skipped).toHaveText(/^Retry test skipped\s*Warning$/);
  await expect(removed).toHaveText(/^Phone check removed\s*Needs approval$/);
  // The skipped one stands on the list with a dash; the removed one is cut out of it, and only the
  // mark that holds the change is filled in.
  await expect(skipped.locator("[data-sign]")).toHaveAttribute("data-sign", "skipped");
  await expect(removed.locator("[data-sign]")).toHaveCount(0);
  await expect(skipped.locator(".bp-mark")).toHaveClass(/bp-mark-normal/);
  await expect(removed.locator(".bp-mark")).toHaveClass(/bp-mark-strong/);
});

test("a check stands level with itself in both lists, and the removed one lies struck below its hole", async ({ page }) => {
  await show(page, "/", LANDING);
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 860 });
    await drawn(page);
    const rows = await page.evaluate(() => ["main", "change"].map((list) => [...document.querySelectorAll(`[data-list='${list}'] li`)].map((e) => e.getBoundingClientRect().top)));
    // The sheets are taped on a little askew.
    if (width > 345) for (const [n, top] of rows[0]!.entries()) expect(Math.abs(top - rows[1]![n]!), `${width}: row ${n + 1}`).toBeLessThan(18);
    const at = await shown(page, { hole: "[data-gap='removed']", sheet: "[data-list='change']", gone: "[data-gone]", strike: ".l-strike", mark: "[data-gap='removed'] .bp-mark .over", asks: "[data-asks]", arrow: ".l-to-gap" });
    expect(at.strike.left, `${width}`).toBeGreaterThan(at.gone.left);
    expect(at.strike.right, `${width}`).toBeLessThan(at.gone.right);
    expect(at.gone.bottom, `${width}: fell out of its hole`).toBeGreaterThan(at.hole.bottom);
    expect(at.gone.top > at.mark.bottom || at.gone.left > at.mark.right, `${width}: clear of what it needs`).toBe(true);
    if (at.asks.left > at.sheet.right) {
      expect(Math.abs(at.asks.left - at.arrow.right - 12), `${width}: from the question`).toBeLessThan(8);
      expect(at.arrow.left, `${width}: into the hole`).toBeLessThan(at.hole.right);
      expect(at.arrow.top, `${width}: into the hole`).toBeGreaterThan(at.hole.top);
    } else {
      expect(Math.abs(at.asks.top - at.arrow.bottom - 6), `${width}: from the question`).toBeLessThan(8);
      expect(Math.abs(at.arrow.top - at.sheet.bottom - 8), `${width}: to the sheet`).toBeLessThan(8);
    }
  }
});

test("every drawn frame keeps room around its words", async ({ page }) => {
  await show(page, "/", LANDING);
  const tight: string[] = [];
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 860 });
    await drawn(page);
    tight.push(
      ...(await page.evaluate((width) => {
        const found: string[] = [];
        for (const frame of document.querySelectorAll("[data-framed], [data-list], [data-landing] .bp-btn, [data-landing] .bp-mark")) {
          const f = frame.getBoundingClientRect();
          const walk = document.createTreeWalker(frame, NodeFilter.SHOW_TEXT);
          for (let n = walk.nextNode(); n; n = walk.nextNode()) {
            const range = document.createRange();
            range.selectNodeContents(n);
            const r = range.getBoundingClientRect();
            if (r.width < 1 || n.parentElement!.closest(".visually-hidden")) continue;
            const room = Math.min(r.left - f.left, f.right - r.right);
            if (room < 6 || r.top < f.top || r.bottom > f.bottom) found.push(`${width}: ${n.textContent} (${room.toFixed(1)})`);
          }
        }
        return found;
      }, width)),
    );
  }
  expect(tight).toEqual([]);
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
  for (const width of [...WIDTHS, ...[...WIDTHS].reverse()]) {
    await page.setViewportSize({ width, height: 860 });
    await drawn(page);
  }
  expect(loops).toEqual([]);
});

test("without motion nothing waits, moves or offers to play", async ({ page }) => {
  await show(page, "/", LANDING);
  expect(await page.evaluate(() => document.querySelector("[data-landing]")!.getAnimations({ subtree: true }).length)).toBe(0);
  await expect(page.locator("[data-drawn]")).toHaveCount(0);
  await expect(page.locator("[data-again]")).toBeHidden();
  const hidden = await page.evaluate(() => [...document.querySelectorAll("[data-landing] path.w, .l-mark path:not(.solid)")].filter((e) => getComputedStyle(e).strokeDashoffset !== "0px").length);
  expect(hidden).toBe(0);
});

test.describe("with motion", () => {
  test.use({ reducedMotion: "no-preference" });

  /** How far the strokes of a drawing still are from drawn: 0 when every one is whole. */
  const left = (page: Page, drawing: string) =>
    page.evaluate((drawing) => Math.max(...[...document.querySelectorAll(`${drawing} path.w`)].map((e) => Number.parseFloat(getComputedStyle(e).strokeDashoffset))), drawing);

  test("a drawing waits for a person and plays once, while its words are always there", async ({ page }) => {
    await show(page, "/", LANDING);
    const lists = page.locator(".l-guards");
    await expect(lists).toHaveAttribute("data-drawn", "wait");
    expect(await left(page, ".l-guards")).toBeGreaterThan(1);
    // Nothing that is written waits with it.
    const faint = await page.evaluate(() =>
      [...document.querySelectorAll("[data-landing] :is(p, h1, h2, h3, li, td, th, figcaption, .bp-mark)")].filter((e) => !e.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && !e.closest(".is-after")).map((e) => e.textContent),
    );
    expect(faint.filter((words) => words !== "Old code" && words !== "New code" && words !== "Test" && words !== "What it proves")).toEqual([]);
    await lists.scrollIntoViewIfNeeded();
    await page.mouse.wheel(0, 500);
    await expect(lists).toHaveAttribute("data-drawn", "run");
    await expect.poll(() => left(page, ".l-guards")).toBe(0);
    await page.evaluate(() => scrollTo({ top: 0, behavior: "instant" }));
    await lists.scrollIntoViewIfNeeded();
    await expect(lists).toHaveAttribute("data-drawn", "run");
    expect(await left(page, ".l-guards")).toBe(0);
  });

  test("the top of the page plays by itself, in the order it is read", async ({ page }) => {
    await show(page, "/", LANDING);
    await expect(page.locator(".l-open")).toHaveAttribute("data-drawn", "run");
    const starts = await page.evaluate(() => [...document.querySelectorAll("[data-says] path.w")].map((e) => Number(getComputedStyle(e).getPropertyValue("--i"))));
    expect(starts).toEqual([...starts].sort((a, b) => a - b));
    expect(new Set(starts).size).toBe(3);
    await expect.poll(() => left(page, ".l-open")).toBe(0);
  });

  test("a phone flips from before to after in place, and then as a person says", async ({ page, isMobile }) => {
    await show(page, "/", LANDING);
    const before = page.locator(".l-side.is-before");
    const after = page.locator(".l-side.is-after");
    if (!isMobile) {
      await expect(before).toBeVisible();
      await expect(after).toBeVisible();
      await expect(page.locator(".l-flips")).toBeHidden();
      return;
    }
    await expect(before).toBeVisible();
    await expect(after).toBeHidden();
    const height = () => page.evaluate(() => document.documentElement.scrollHeight);
    const was = await height();
    const [first, second] = [await before.boundingBox(), await after.boundingBox()];
    expect(first).toEqual(second);
    await page.locator(".l-sides").scrollIntoViewIfNeeded();
    await page.evaluate(() => scrollBy({ top: 400, behavior: "instant" }));
    // It flips by itself 3.4 seconds after a person reached it.
    await expect(after).toBeVisible({ timeout: 15_000 });
    await expect(before).toBeHidden();
    const [toBefore, toAfter] = [page.getByRole("button", { name: "Before" }), page.getByRole("button", { name: "After" })];
    await expect(toAfter).toHaveAttribute("aria-pressed", "true");
    await toBefore.focus();
    // Focus brings it into view first; the page has come to rest once two looks agree.
    let last = -1;
    await expect.poll(async () => last === (last = await page.evaluate(() => scrollY))).toBe(true);
    const scrolled = await page.evaluate(() => scrollY);
    await page.keyboard.press("Enter");
    await expect(before).toBeVisible();
    await expect(after).toBeHidden();
    await expect(toBefore).toHaveAttribute("aria-pressed", "true");
    await expect(toBefore).toBeFocused();
    await toAfter.tap();
    await expect(after).toBeVisible();
    expect(await height()).toBe(was);
    expect(await page.evaluate(() => scrollY), "nothing scrolled").toBe(scrolled);
  });

  test("a person who picks a side first is not flipped away from it", async ({ page, isMobile }) => {
    test.skip(!isMobile, "a wide page shows both");
    await show(page, "/", LANDING);
    await page.locator(".l-flips").scrollIntoViewIfNeeded();
    await page.evaluate(() => scrollBy({ top: 400, behavior: "instant" }));
    await expect(page.locator(".l-sides")).toHaveAttribute("data-drawn", "run");
    await page.getByRole("button", { name: "Before" }).tap();
    // Longer than it takes to flip by itself.
    await page.waitForTimeout(4000);
    await expect(page.locator(".l-side.is-before")).toBeVisible();
  });

  test("scrolling with a finger on the checkout leaves it to flip by itself, and a tap on it does not", async ({ page, isMobile }) => {
    test.skip(!isMobile, "a wide page shows both");
    await show(page, "/", LANDING);
    const sides = page.locator(".l-sides");
    const reach = async () => {
      await sides.evaluate((e) => e.scrollIntoView({ block: "center", behavior: "instant" }));
      await expect(sides).toHaveAttribute("data-drawn", "run");
      const at = (await page.locator(".is-before .l-shop-title").boundingBox())!;
      return { x: at.x + at.width / 2, y: at.y + at.height / 2 };
    };
    // What the page is told of the finger, and which side shows then.
    await page.evaluate(() => {
      const told: string[] = [];
      Object.assign(window, { told });
      for (const type of ["pointerdown", "pointercancel", "pointerup"]) addEventListener(type, () => told.push(`${type} ${document.querySelector<HTMLElement>(".l-sides")!.dataset.side}`), true);
    });
    const told = () => page.evaluate(() => (window as unknown as { told: string[] }).told);
    const { x, y } = await reach();
    const from = await page.evaluate(() => scrollY);
    // A finger of its own, which the browser takes for a scroll, as on a phone.
    const finger = await page.context().newCDPSession(page);
    await finger.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y }] });
    for (let moved = 15; moved <= 120; moved += 15) await finger.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x, y: y - moved }] });
    await finger.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    await expect.poll(() => page.evaluate(() => scrollY), "the page moved with the finger").toBeGreaterThan(from + 50);
    expect(await told()).toEqual(["pointerdown before", "pointercancel before"]);
    await expect(sides, "it flips all the same").toHaveAttribute("data-side", "after", { timeout: 9000 });

    await page.reload();
    const tapped = await reach();
    await page.touchscreen.tap(tapped.x, tapped.y);
    await expect(sides).toHaveAttribute("data-side", "before");
    // By the page's own clock, longer than it takes to flip by itself.
    await page.evaluate(() => new Promise((done) => setTimeout(done, 4000)));
    await expect(sides).toHaveAttribute("data-side", "before");
  });

  test("the details fall out of the old form when a person is there, and again each time they pay again", async ({ page }) => {
    await show(page, "/", LANDING);
    const fallen = async () => {
      const { form, all } = await letters(page);
      return all.filter((l) => l.top > form).length;
    };
    expect(await fallen(), "still in their fields").toBe(0);
    await page.locator(".l-sides").evaluate((e) => e.scrollIntoView({ block: "center", behavior: "instant" }));
    await expect.poll(fallen).toBe(29);
    if (await page.locator(".l-flips").isVisible()) await page.locator("[data-to='before']").click();
    const again = page.getByRole("button", { name: "Pay again on the old page" });
    // They stand in their fields for a moment only, so the page looks itself: a second after the
    // press, just before they are lost again, at where each letter's way back ends.
    await again.evaluate((e) => {
      const typedIn = new Promise<number>((done) =>
        e.addEventListener(
          "click",
          () =>
            setTimeout(() => {
              const all = [...document.querySelectorAll(".is-before .l-letter")];
              for (const motion of all.flatMap((letter) => letter.getAnimations())) motion.finish();
              const form = document.querySelector(".is-before .l-shop")!.getBoundingClientRect().bottom;
              done(all.filter((letter) => letter.getBoundingClientRect().top > form).length);
            }, 1000),
          { once: true },
        ),
      );
      Object.assign(window, { typedIn });
    });
    await again.focus();
    await page.keyboard.press("Enter");
    expect(await page.evaluate(() => (window as unknown as { typedIn: Promise<number> }).typedIn), "typed in again").toBe(0);
    await expect.poll(fallen, "and lost again").toBe(29);
    await expect(page.locator(".is-before [role=status]")).toHaveText("The payment failed again. The details are gone again.");
    if (await page.locator(".l-flips").isVisible()) await page.locator("[data-to='after']").click();
    await page.getByRole("button", { name: "Pay again on the new page" }).click();
    await expect(page.locator(".is-after [role=status]")).toHaveText("The payment failed again. The details are still there.");
    await expect(page.locator(".is-after .l-fields i").first()).toHaveText("Robin Vale");
  });

  test("the glass comes down only once the bug is there", async ({ page }) => {
    await show(page, "/", LANDING);
    const glass = page.locator("[data-test='catches'] .l-glass");
    await expect(glass).toHaveCSS("opacity", "0");
    // Where the bug is in the very frame in which the glass first shows.
    const past = await page.locator(".l-prove table").evaluate(
      (table) =>
        new Promise<number>((done) => {
          table.scrollIntoView({ block: "center", behavior: "instant" });
          const of = (s: string) => table.querySelector(`[data-test='catches'] ${s}`)!;
          const look = () => {
            if (getComputedStyle(of(".l-glass")).opacity === "0") requestAnimationFrame(look);
            else done(of(".l-bug").getBoundingClientRect().left - of("td").getBoundingClientRect().left);
          };
          look();
        }),
    );
    expect(past, "at the old code").toBeGreaterThan(0);
    await expect(glass).toHaveCSS("opacity", "1");
  });

  test("the keyboard also reaches what only moves", async ({ page, isMobile }) => {
    await show(page, "/", LANDING);
    await page.getByRole("main").getByRole("link", { name: "Set up Fearlezz" }).focus();
    const reached: string[] = [];
    for (let i = 0; i < (isMobile ? 5 : 4); i++) {
      await page.keyboard.press("Tab");
      reached.push(await page.evaluate(() => (document.activeElement!.getAttribute("aria-label") ?? document.activeElement!.textContent!).trim()));
    }
    expect(reached).toEqual(isMobile ? ["Before", "After", "Pay again on the old page", "Play it again", "Copy instruction"] : ["Pay again on the old page", "Pay again on the new page", "Play it again", "Copy instruction"]);
  });

  test("a choice made before the page plays is kept, and nobody is flipped away from what has the focus", async ({ page, isMobile }) => {
    test.skip(!isMobile, "a wide page shows both");
    await show(page, "/", LANDING);
    const sides = page.locator(".l-sides");
    // Pressed without scrolling to it, so the play has not begun.
    await page.locator("[data-to='before']").evaluate((e: HTMLElement) => e.click());
    await expect(sides).toHaveAttribute("data-drawn", "wait");
    await sides.evaluate((e) => e.scrollIntoView({ block: "center", behavior: "instant" }));
    await expect(sides).toHaveAttribute("data-drawn", "run");
    await page.waitForTimeout(4000);
    await expect(sides).toHaveAttribute("data-side", "before");

    await page.reload();
    const again = page.getByRole("button", { name: "Pay again on the old page" });
    await again.focus();
    await expect(sides).toHaveAttribute("data-drawn", "run");
    await page.waitForTimeout(4000);
    await expect(again).toBeFocused();
    await expect(sides).toHaveAttribute("data-side", "before");

    // Pressed by a tool that neither points nor moves the focus.
    await page.reload();
    await sides.evaluate((e) => e.scrollIntoView({ block: "center", behavior: "instant" }));
    await expect(sides).toHaveAttribute("data-drawn", "run");
    await again.evaluate((e: HTMLElement) => e.click());
    await page.waitForTimeout(4000);
    await expect(sides).toHaveAttribute("data-side", "before");
  });

  test("what has the focus stays there when a wide page becomes a narrow one", async ({ page, isMobile }) => {
    test.skip(isMobile, "starts on a wide page");
    await show(page, "/", LANDING);
    const again = page.getByRole("button", { name: "Pay again on the new page" });
    await again.focus();
    await page.setViewportSize({ width: 412, height: 860 });
    await expect(page.locator(".l-flips")).toBeVisible();
    await expect(again).toBeVisible();
    await expect(again).toBeFocused();
  });

  test("paying again while the details still fall puts each back in its field", async ({ page }) => {
    await show(page, "/", LANDING);
    // All in the page itself, since the letters fall, and stand in their fields, only for a moment.
    const { motions, away } = await page.evaluate(
      () =>
        new Promise<{ motions: number[]; away: number }>((done) => {
          document.querySelector(".l-sides")!.scrollIntoView({ block: "center", behavior: "instant" });
          const all = [...document.querySelectorAll<HTMLElement>(".l-letter")];
          const moved = (e: HTMLElement) => !/^(none|matrix\(1, 0, 0, 1, 0, 0\))$/.test(getComputedStyle(e).transform);
          const look = () => {
            if (!all.some((e) => e.getAnimations().length && moved(e))) {
              requestAnimationFrame(look);
              return;
            }
            // Pays while a letter is on its way, and looks where each comes to rest.
            document.querySelector<HTMLElement>(".is-before button.l-shop-go")!.click();
            const motions = all.map((e) => e.getAnimations().length);
            for (const motion of all.flatMap((e) => e.getAnimations())) motion.finish();
            done({ motions, away: all.filter(moved).length });
          };
          look();
        }),
    );
    // Every letter has one motion, and none left over from before that would take it back.
    expect(motions).toEqual(Array(29).fill(1));
    expect(away).toBe(0);
  });

  test("what only moves shows its focus too, and is as easy to press", async ({ page, isMobile }) => {
    await show(page, "/", LANDING);
    for (const button of await page.locator("[data-to], button.l-shop-go, [data-again]").all()) {
      if (!(await button.isVisible())) continue;
      await button.focus();
      await page.keyboard.press("Shift+Tab");
      await page.keyboard.press("Tab");
      await expect(button).toBeFocused();
      const { name, high, shows } = await button.evaluate((e) => {
        const ring = e.querySelector(".focus");
        return { name: e.textContent, high: e.getBoundingClientRect().height, shows: ring ? getComputedStyle(ring).opacity === "1" : getComputedStyle(e).outlineStyle !== "none" };
      });
      expect(shows, `${name} shows its focus`).toBe(true);
      if (isMobile) expect(high, `${name}`).toBeGreaterThanOrEqual(44);
    }
  });

  test("the recording plays again when asked, both runs from their start", async ({ page }) => {
    await show(page, "/", LANDING);
    const again = page.locator("[data-again]");
    await again.scrollIntoViewIfNeeded();
    const covers = (press = false) =>
      page.evaluate((press) => {
        if (press) document.querySelector<HTMLElement>("[data-again]")!.click();
        const of = (s: string) => document.querySelector(s)!.getBoundingClientRect();
        return [of(".is-now [data-keys]").top < of(".is-now [data-pay]").bottom - 20, of(".is-next [data-keys]").top < of(".is-next .l-phone").bottom - 100, of(".is-next [data-pay]").bottom < of(".is-next [data-keys]").top];
      }, press);
    // Both came to their end the first time, so what follows is the second.
    await page.locator("[data-next]").evaluate((e) => e.scrollIntoView({ block: "center", behavior: "instant" }));
    await expect.poll(() => covers(), { timeout: 9000 }).toEqual([true, true, true]);
    // Its keyboard starts closed, comes up over the button, and in the next run under it.
    expect((await covers(true)).slice(0, 2)).toEqual([false, false]);
    // Each plays when it is reached, and on a phone the next run is further down.
    await expect.poll(async () => (await covers())[0], { timeout: 9000 }).toBe(true);
    await page.locator("[data-next]").evaluate((e) => e.scrollIntoView({ block: "center", behavior: "instant" }));
    await expect.poll(() => covers(), { timeout: 9000 }).toEqual([true, true, true]);
    await expect.poll(() => left(page, "[data-film]")).toBe(0);
  });

  test("landing: before, on a phone", async ({ page, isMobile }) => {
    test.skip(!isMobile, "a wide page shows both");
    await show(page, "/", LANDING);
    await page.locator(".l-sides").scrollIntoViewIfNeeded();
    await page.evaluate(() => scrollBy({ top: 400, behavior: "instant" }));
    await expect(page.locator(".l-sides")).toHaveAttribute("data-drawn", "run");
    await page.getByRole("button", { name: "Before" }).click();
    await page.mouse.move(0, 0);
    await expect.poll(() => left(page, ".l-sides")).toBe(0);
    await expect(page.locator("#proof")).toHaveScreenshot(["landing", "before", "light.png"]);
  });
});

test("the keyboard reaches everything a person can press, and each shows that it has the focus", async ({ page, isMobile }) => {
  await show(page, "/", LANDING);
  const reached: string[] = [];
  for (let i = 0; i < 20; i++) {
    await page.keyboard.press("Tab");
    const at = await page.evaluate(() => {
      const e = document.activeElement as HTMLElement | null;
      if (!e?.closest("[data-landing]")) return null;
      const ring = e.querySelector(".focus");
      const shows = ring ? getComputedStyle(ring).opacity === "1" : getComputedStyle(e).outlineStyle !== "none";
      return { name: e.getAttribute("aria-label") ?? e.textContent!.trim(), shows };
    });
    if (!at) break;
    expect(at.shows, at.name).toBe(true);
    reached.push(at.name);
  }
  expect(reached).toEqual([
    "Fearlezz",
    ...(isMobile ? [] : ["See the proof", "Set up"]),
    "GitHub",
    "Sign in",
    "See the proof",
    "Set up Fearlezz",
    "Copy instruction",
    "Read the setup guide",
    expect.stringMatching(/^(Passed|Failed) .+/),
    "GitHub",
    "Setup guide",
    "Sign in",
  ]);
});

test("everything a finger presses on a phone is at least 44 pixels high", async ({ page, isMobile }) => {
  test.skip(!isMobile, "for fingers");
  await show(page, "/", LANDING);
  const small = await page.evaluate(() =>
    [...document.querySelectorAll<HTMLElement>("[data-landing] :is(a, button)")].filter((e) => e.checkVisibility()).map((e) => [e.textContent!.trim(), e.getBoundingClientRect().height] as const).filter(([, height]) => height < 44),
  );
  expect(small).toEqual([]);
});

test("it signs in, and leads to the setup, the source and this site's own proof", async ({ page }) => {
  await page.route("**/login**", (route) => route.fulfill({ body: "signing in" }));
  await show(page, "/", LANDING);
  for (const link of await page.locator("a[data-sign-in]").all()) await expect(link).toHaveAttribute("href", SIGN_IN);
  await expect(page.getByRole("link", { name: "Read the setup guide" })).toHaveAttribute("href", SETUP);
  await expect(page.locator("a[data-site-proof]")).toHaveAttribute("href", "/fearlezz-dev/fearlezz");
  // Each link within the page leads to a part that is there.
  const targets = await page.locator('[data-landing] a[href^="#"]').evaluateAll((all) => all.map((a) => !!document.querySelector(a.getAttribute("href")!)));
  expect(targets.length).toBeGreaterThan(0);
  expect(targets).not.toContain(false);
  await page.getByRole("main").getByRole("link", { name: "See the proof" }).click();
  await expect(page.getByRole("heading", { name: "What would your customer see?" })).toBeInViewport();
  await page.locator("a[data-sign-in]").last().click();
  await expect(page).toHaveURL((url) => url.pathname === "/login");
});

test("without a proof of its own to show, the site names none", async ({ page }) => {
  await show(page, "/", HOME_STATES["signed-out-quiet"]!);
  await expect(page.locator("footer")).toBeVisible();
  await expect(page.locator("[data-site-proof]")).toHaveCount(0);
  await expect(page.locator("footer")).not.toContainText(/proof|proved/i);
});

test("the instruction is copied exactly, and says so", async ({ page, context }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await show(page, "/", LANDING);
  await expect(page.locator("[data-setup-line]")).toHaveText(INSTRUCTION, { useInnerText: false });
  await expect(page.locator("[data-bug]")).toHaveAttribute("data-bug", "loose");
  await page.getByRole("button", { name: "Copy instruction" }).click();
  await expect(page.locator("[data-copy-setup]")).toHaveText("Copied");
  // The bug that got past a test is caught here, and stays so.
  await expect(page.locator("[data-bug]")).toHaveAttribute("data-bug", "caught");
  await expect(page.locator("[data-bug] .l-glass")).toHaveCSS("opacity", "1");
  await expect(page.locator("[data-copy-said]")).toHaveText("Copied");
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(INSTRUCTION);
});

test("when copying fails the instruction is selected to copy by hand, and says so only when it is", async ({ page }) => {
  await page.addInitScript(() => Object.defineProperty(navigator, "clipboard", { value: { writeText: () => Promise.reject(new Error("refused")) } }));
  await show(page, "/", LANDING);
  const said = page.locator("[data-copy-said]");
  await page.locator("[data-copy-setup]").click();
  await expect(said).toHaveText("Copy the selected instruction with your browser’s Copy command.");
  await expect(said).toBeVisible();
  await expect(page.locator("[data-copy-setup]")).toHaveText("Copy instruction");
  expect(await page.evaluate(() => getSelection()!.toString().trim())).toBe(INSTRUCTION);
  await page.evaluate(() => {
    getSelection()!.removeAllRanges();
    Selection.prototype.selectAllChildren = () => {};
  });
  await page.locator("[data-copy-setup]").click();
  await expect(said).toHaveText("Copy the instruction with your browser’s Copy command.");
});

test("copying again starts its word anew, however fast it is pressed", async ({ page }) => {
  // The first press is answered last.
  await page.addInitScript(() => {
    let presses = 0;
    Object.defineProperty(navigator, "clipboard", { value: { writeText: () => (presses++ ? Promise.resolve() : new Promise((_, no) => setTimeout(() => no(new Error("late")), 400))) } });
  });
  await show(page, "/", LANDING);
  // Looked at by the page's own clock, since the word stands there for 2.2 seconds only.
  const [overtaken, between, still] = await page.locator("[data-copy-setup]").evaluate(async (e: HTMLElement) => {
    const after = (ms: number) => new Promise<string[]>((done) => setTimeout(() => done([e.textContent!.trim(), document.querySelector("[data-copy-said]")!.textContent!.trim()]), ms));
    e.click();
    e.click();
    const overtaken = await after(700);
    e.click();
    return [overtaken, ...(await Promise.all([after(30), after(2100)]))];
  });
  expect(overtaken, "the late answer to the first press says nothing").toEqual(["Copied", "Copied"]);
  expect(between, "gone for a moment, so it is said again").toEqual(["Copy instruction", ""]);
  expect(still, "not cut short by the time of the press before").toEqual(["Copied", "Copied"]);
});

test("the page is the same paper and blueprint in light and dark", async ({ page }) => {
  await show(page, "/", LANDING);
  const looks: Buffer[] = [];
  for (const theme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await drawn(page);
    // Without the last pixel: the emulated phone is not a whole number of pixels wide, and the
    // browser fills the rest of that one with its own backdrop.
    const size = await page.evaluate(() => ({ width: innerWidth - 1, height: document.documentElement.scrollHeight - 1 }));
    looks.push(await page.screenshot({ fullPage: true, animations: "disabled", clip: { x: 0, y: 0, ...size } }));
  }
  expect(looks[0]!.equals(looks[1]!)).toBe(true);
});

// The whole page in both themes is a still of `home/signed-out` (pages.look.ts); these are the
// states a person or their window brings it to.
test("landing: a short window", async ({ page }) => {
  const width = page.viewportSize()!.width;
  await page.setViewportSize({ width, height: 480 });
  await show(page, "/", LANDING);
  await expect(page).toHaveScreenshot(["landing", "short-window", "light.png"]);
});

test("landing: copy by hand", async ({ page }) => {
  await page.addInitScript(() => Object.defineProperty(navigator, "clipboard", { value: { writeText: () => Promise.reject(new Error("refused")) } }));
  await show(page, "/", LANDING);
  await page.locator("[data-copy-setup]").click();
  await expect(page.locator("[data-copy-said]")).toBeVisible();
  await expect(page).toHaveScreenshot(["landing", "copy-by-hand", "light.png"]);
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
