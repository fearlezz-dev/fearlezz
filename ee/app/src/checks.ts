// What the repository page works out of a check's runs.

/** Whether a check's newest run took clearly longer than it typically does: a quarter more,
 * and at least five seconds. */
export function slower(median: number, newest: number): boolean {
  return newest > median * 1.25 && newest - median >= 5;
}

/** How many of `runs` passed, and that as a whole percentage. */
export function passRate(runs: { passed: boolean }[]): { passed: number; percent: number } {
  const passed = runs.filter((r) => r.passed).length;
  return { passed, percent: runs.length ? Math.round((passed / runs.length) * 100) : 0 };
}
