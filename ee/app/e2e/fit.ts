// Whether a shell page fits its window: what runs past the window's right edge, which a phone
// cuts off.

import type { Page } from "@playwright/test";

/** What runs past the window's right edge, outside a part meant to scroll sideways: nothing, on
 * any viewport, or a phone cuts it off. Pencil drawings may reach past their boxes. */
export function cutOff(page: Page): Promise<string[]> {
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
