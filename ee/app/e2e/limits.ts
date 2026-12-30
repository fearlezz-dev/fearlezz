import type { Page } from "@playwright/test";

/** Has every time limit of `ms` the page sets from now on run out only when the test calls what this
 * returns, so that nothing waits for it. */
export async function limits(page: Page, ms: number): Promise<() => Promise<void>> {
  await page.evaluate((ms) => {
    const real = AbortSignal.timeout.bind(AbortSignal);
    const set: AbortController[] = [];
    AbortSignal.timeout = (of) => {
      if (of !== ms) return real(of);
      const limit = new AbortController();
      set.push(limit);
      return limit.signal;
    };
    Object.assign(window, { passLimits: () => set.forEach((limit) => limit.abort(new DOMException("time is up", "TimeoutError"))) });
  }, ms);
  return () => page.evaluate(() => (window as unknown as { passLimits: () => void }).passLimits());
}
