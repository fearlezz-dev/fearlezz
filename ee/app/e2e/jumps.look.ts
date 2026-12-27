// The links to a page's sections (`Jumps` in Sheet.tsx), which the repositories page and a
// repository's page share: big enough for a thumb on a phone, on one row that slides sideways, and
// slim beside the title on a desktop. The keyboard follows them on both, with its outline whole.
// The stills of the outline on a phone are `<screen>/jump-focus/<theme>`.

import { expect, test } from "@playwright/test";
import { show } from "./host";
import { HOME_STATES, REPOSITORY_PATH, REPOSITORY_STATES } from "./states";

const PAGES = [
  { name: "the repositories page", screen: "repositories", path: "/repositories", world: HOME_STATES.waits!, sections: ["repositories", "mine"], slides: false },
  { name: "a repository's page", screen: "repository", path: REPOSITORY_PATH, world: REPOSITORY_STATES.works!, sections: ["work", "time", "health", "checks", "releases", "admin"], slides: true },
];

for (const { name, screen, path, world, sections, slides } of PAGES) {
  test(`${name}: a section link is 44px tall on a phone and stays slim on a desktop`, async ({ page, isMobile }) => {
    await show(page, path, world);
    const links = page.locator(".rp-jumps a");
    await expect(links).toHaveCount(sections.length);
    const boxes = await links.evaluateAll((all) =>
      all.map((a) => {
        const { top, height } = a.getBoundingClientRect();
        return { top, height };
      }),
    );
    for (const [i, box] of boxes.entries()) {
      if (isMobile) expect(box.height, sections[i]).toBeGreaterThanOrEqual(44);
      else expect(box.height, sections[i]).toBeLessThan(32);
      expect(box.top, `${sections[i]} is on the one row`).toBe(boxes[0]!.top);
    }
  });

  test(`${name}: the keyboard follows the section links, and the page never slides sideways`, async ({ page, isMobile }) => {
    await show(page, path, world);
    const links = page.locator(".rp-jumps a");
    const strip = page.locator(".rp-jumps");
    const room = await strip.evaluate((e) => e.scrollWidth - e.clientWidth);
    if (isMobile && slides) expect(room, "the row slides").toBeGreaterThan(0);
    else expect(room, "the row fits").toBeLessThanOrEqual(0);
    await links.first().focus();
    for (let i = 1; i < sections.length; i++) await page.keyboard.press("Tab");
    await expect(links.last()).toBeFocused();
    await expect(links.last(), "the row slid to it").toBeInViewport({ ratio: 1 });
    // The shell hides what is too wide, yet the focus still slides it: only the row itself may move.
    const slid = await strip.evaluate((e) => {
      const moved: string[] = [];
      for (let at = e.parentElement; at; at = at.parentElement) if (at.scrollLeft !== 0) moved.push(at.className || at.tagName);
      return moved;
    });
    expect(slid, "nothing around the row slid").toEqual([]);
    await page.keyboard.press("Enter");
    await expect(page.locator(`#section-${sections.at(-1)}`)).toBeFocused();
  });

  test(`${name}: the outline of the section link the keyboard is on is whole`, async ({ page, isMobile }) => {
    await show(page, path, world);
    const links = page.locator(".rp-jumps a");
    await links.first().focus();
    const whole = (i: number) => expect.poll(() => links.nth(i).evaluate(cutOutline), `the outline of ${sections[i]}`).toEqual([]);
    await whole(0);
    for (let i = 1; i < sections.length; i++) {
      await page.keyboard.press("Tab");
      await whole(i);
    }
    for (let i = sections.length - 2; i >= 0; i--) {
      await page.keyboard.press("Shift+Tab");
      await whole(i);
    }
    if (!isMobile) return;
    for (const theme of ["light", "dark"] as const) {
      await page.emulateMedia({ colorScheme: theme });
      expect(await links.first().evaluate(outlineContrast), `the outline on the link, ${theme}`).toBeGreaterThanOrEqual(3);
      await expect(page).toHaveScreenshot([screen, "jump-focus", `${theme}.png`]);
    }
  });

  test(`${name}: a press on a section link does not slide the row under the finger`, async ({ page }) => {
    await show(page, path, world);
    const strip = page.locator(".rp-jumps");
    const cut = page.locator(".rp-jumps a").last();
    // Pressed by its left edge, as far as the row shows it.
    await strip.evaluate((row) => {
      const link = row.lastElementChild!.getBoundingClientRect();
      row.scrollLeft += link.left + 20 - row.getBoundingClientRect().right;
    });
    const before = await strip.evaluate((row) => row.scrollLeft);
    const { x, y, height } = (await cut.boundingBox())!;
    await page.mouse.move(x + 8, y + height / 2);
    await page.mouse.down();
    await expect(cut).toBeFocused();
    expect(await strip.evaluate((row) => row.scrollLeft)).toBe(before);
    await page.mouse.up();
    await expect(page.locator(`#section-${sections.at(-1)}`)).toBeFocused();
  });
}

/** The sides of `link`'s focus outline that a part around it cuts off, or that it has none. */
function cutOutline(link: Element): string[] {
  const { outlineStyle, outlineWidth, outlineOffset } = getComputedStyle(link);
  if (document.activeElement !== link || !link.matches(":focus-visible") || outlineStyle === "none" || parseFloat(outlineWidth) === 0) return ["no outline"];
  const reach = parseFloat(outlineWidth) + parseFloat(outlineOffset);
  const box = link.getBoundingClientRect();
  const cut: string[] = [];
  for (let at = link.parentElement; at; at = at.parentElement) {
    if (getComputedStyle(at).overflowX === "visible") continue;
    const room = at.getBoundingClientRect();
    // Sliding to a link stops on a whole pixel, so less than one may be missing.
    if (box.left - reach < room.left - 0.99) cut.push(`left by ${at.className}`);
    if (box.top - reach < room.top - 0.99) cut.push(`top by ${at.className}`);
    if (box.right + reach > room.right + 0.99) cut.push(`right by ${at.className}`);
    if (box.bottom + reach > room.bottom + 0.99) cut.push(`bottom by ${at.className}`);
  }
  return cut;
}

/** The WCAG contrast of `link`'s focus outline against its own background, which it is drawn on. */
function outlineContrast(link: Element): number {
  const { outlineColor, backgroundColor } = getComputedStyle(link);
  const light = (color: string) => {
    const [r, g, b] = color.match(/[\d.]+/g)!.map((n) => {
      const c = Number(n) / 255;
      return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
  };
  const [dim, bright] = [light(outlineColor), light(backgroundColor)].sort((a, b) => a - b);
  return (bright! + 0.05) / (dim! + 0.05);
}
