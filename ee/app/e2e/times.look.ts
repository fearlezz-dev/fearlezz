// What the film tests note of how long the pages' animations are set to take (times.ts), on a page
// of known animations. It takes no pictures.

import { type Page, expect, test } from "@playwright/test";
import { type Animated, timing } from "./times";

test.use({ reducedMotion: "no-preference" });
test.skip(({ isMobile }) => isMobile, "the same page on every screen");

/** Shows `body` styled by `css`, noting its animations. */
async function shown(page: Page, css: string, body: string): Promise<Animated[]> {
  const animated = await timing(page);
  await page.route("**/times", (r) => r.fulfill({ contentType: "text/html", body: `<!doctype html><style>${css}</style>${body}` }));
  await page.goto("/times");
  return animated;
}

/** The notes on what `who` names, once there are `n` of them. */
async function noted(animated: Animated[], who: string, n: number): Promise<Omit<Animated, "who">[]> {
  const of = () => animated.filter((a) => a.who === who).map(({ who: _, ...a }) => a);
  await expect.poll(() => of().length).toBe(n);
  return of();
}

const add = (page: Page, selector: string, name: string) => page.evaluate(([s, c]) => document.querySelector(s!)!.classList.add(c!), [selector, name]);

test("times: a style's transition, with its delay apart", async ({ page }) => {
  const animated = await shown(page, ".a { opacity: 0; transition: opacity 0.32s 0.1s } .a.on { opacity: 1 }", '<p class="a">x</p>');
  await add(page, ".a", "on");
  expect(await noted(animated, "p.a.on", 1)).toEqual([{ what: "transition opacity", ms: 320, after: 100 }]);
});

test("times: a text field's border", async ({ page }) => {
  const animated = await shown(page, "textarea { border: 1px solid red; transition: border-color 0.15s } textarea:focus { border-color: blue }", "<textarea></textarea>");
  await page.locator("textarea").focus();
  const sides = await noted(animated, "textarea", 4);
  expect(sides.map((s) => s.what).sort()).toEqual(["bottom", "left", "right", "top"].map((s) => `transition border-${s}-color`));
  expect(new Set(sides.map((s) => s.ms))).toEqual(new Set([150]));
});

test("times: a transition turned back halfway takes what its style says, not what was left", async ({ page }) => {
  const css = "textarea { border: 1px solid red; margin: 0; transition: border-color 2s, margin 1s } textarea:focus { border-color: blue; margin: 9px }";
  const animated = await shown(page, css, "<textarea></textarea>");
  await page.locator("textarea").focus();
  await noted(animated, "textarea", 8);
  await page.waitForTimeout(150);
  await page.locator("textarea").blur();
  const all = await noted(animated, "textarea", 16);
  expect(all.filter((a) => a.what.includes("border")).map((a) => a.ms)).toEqual(Array(8).fill(2000));
  expect(all.filter((a) => a.what.includes("margin")).map((a) => a.ms)).toEqual(Array(8).fill(1000));
});

test("times: a keyframe animation, on an element and on what a style draws beside it", async ({ page }) => {
  const css = "@keyframes rise { from { opacity: 0 } } .b { animation: rise 0.5s 0.1s both } .b::after { content: 'x'; animation: rise 0.2s 3 }";
  const animated = await shown(page, css, '<p class="b">x</p>');
  expect(await noted(animated, "p.b", 1)).toEqual([{ what: "animation rise", ms: 500, after: 100 }]);
  expect(await noted(animated, "p.b::after", 1)).toEqual([{ what: "animation rise", ms: 600, after: 0 }]);
});

test("times: an animation started in code, also one stopped before it is drawn", async ({ page }) => {
  const animated = await shown(page, "", '<div class="box"><i></i></div>');
  await page.evaluate(() => {
    document.querySelector("i")!.animate([{ opacity: 0 }, {}], { duration: 340 }).cancel();
    document.querySelector(".box")!.animate([{ opacity: 0 }, {}], 80);
  });
  expect(await noted(animated, ".box i", 1)).toEqual([{ what: "from code", ms: 340, after: 0 }]);
  expect(await noted(animated, "div.box", 1)).toEqual([{ what: "from code", ms: 80, after: 0 }]);
});

test("times: a page too busy to draw misses none, also one over before the page draws again", async ({ page }) => {
  const css = "@keyframes turn { from { rotate: 9deg } } .a { transition: opacity 0.05s 0.01s } .a.on { opacity: 0.5; animation: turn 0.02s 0.01s 2 }";
  const animated = await shown(page, css, '<p class="a">x</p>');
  await page.evaluate(() => {
    const busy = () => {
      const until = performance.now() + 400;
      while (performance.now() < until);
    };
    const { port1, port2 } = new MessageChannel();
    port1.onmessage = busy;
    // The frame that starts them draws, and the next comes long after they ended.
    requestAnimationFrame(() => {
      document.querySelector(".a")!.classList.add("on");
      port2.postMessage(0);
    });
  });
  const all = await noted(animated, "p.a.on", 2);
  expect(all.sort((a, b) => a.what.localeCompare(b.what))).toEqual([
    { what: "animation turn", ms: 40, after: 10 },
    { what: "transition opacity", ms: 50, after: 10 },
  ]);
});

test("times: a button pressed is noted both ways, also when the press takes it away before it is drawn", async ({ page }) => {
  const css = ".b { transition: scale 0.22s } .b:active { scale: 0.9; transition: scale 0.07s }";
  const animated = await shown(page, css, '<button class="b" onpointerdown="this.remove()">x</button>');
  await page.locator(".b").hover();
  await page.mouse.down();
  await expect(page.locator(".b")).toHaveCount(0);
  expect(await noted(animated, "button.b", 2)).toEqual([220, 70].map((ms) => ({ what: "transition scale", ms, after: 0 })));
});

test("times: elements alike are told apart by what they are in", async ({ page }) => {
  const css = ".fill i { transition: opacity 0.1s } .line i { transition: opacity 0.2s } .on i { opacity: 0 }";
  const animated = await shown(page, css, '<p class="fill"><i class="d">x</i></p><p class="line"><i class="d">x</i></p>');
  await add(page, ".fill", "on");
  await add(page, ".line", "on");
  expect((await noted(animated, ".fill.on i.d", 1))[0]!.ms).toBe(100);
  expect((await noted(animated, ".line.on i.d", 1))[0]!.ms).toBe(200);
});

test("times: what never ends, such as a spinner, is not noted", async ({ page }) => {
  const animated = await shown(page, "@keyframes spin { to { rotate: 1turn } } .s { animation: spin 0.8s linear infinite } .t { animation: spin 0.1s }", '<i class="s">x</i><i class="t">x</i>');
  await noted(animated, "i.t", 1);
  expect(await noted(animated, "i.s", 0)).toEqual([]);
});
