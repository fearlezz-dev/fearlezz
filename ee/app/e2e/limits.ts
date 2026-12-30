import type { Page } from "@playwright/test";

/** Notes every time limit the page sets from its first line on; what it returns reads them. Called
 * after `serve`, whose clock brings time limits of its own. */
export async function noted(page: Page): Promise<() => Promise<number[]>> {
  await page.addInitScript(() => {
    const real = AbortSignal.timeout.bind(AbortSignal);
    const set: number[] = [];
    AbortSignal.timeout = (of) => {
      set.push(of);
      return real(of);
    };
    Object.assign(window, { limitsSet: set });
  });
  return () => page.evaluate(() => (window as unknown as { limitsSet: number[] }).limitsSet);
}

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
