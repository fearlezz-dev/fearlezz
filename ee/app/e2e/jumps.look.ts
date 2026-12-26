// The links to a page's sections (`Jumps` in Sheet.tsx), which the repositories page and a
// repository's page share: big enough for a thumb on a phone, on one row that slides sideways, and
// slim beside the title on a desktop. The keyboard follows them on both.

import { expect, test } from "@playwright/test";
import { show } from "./host";
import { HOME_STATES, REPOSITORY_PATH, REPOSITORY_STATES } from "./states";

const PAGES = [
  { name: "the repositories page", path: "/repositories", world: HOME_STATES.waits!, sections: ["repositories", "mine"], slides: false },
  { name: "a repository's page", path: REPOSITORY_PATH, world: REPOSITORY_STATES.works!, sections: ["work", "time", "health", "checks", "releases", "admin"], slides: true },
];

for (const { name, path, world, sections, slides } of PAGES) {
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
}
