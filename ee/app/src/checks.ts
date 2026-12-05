// How the landing page and the repository page word a check's times.

/** Seconds as people read a check's time. */
export function took(seconds: number): string {
  if (seconds < 1) return "under 1 s";
  // Rounded once, so 119.6 s reads 2 min, never 1 min 60 s.
  const whole = Math.round(seconds);
  if (whole < 60) return `${whole} s`;
  const minutes = Math.floor(whole / 60);
  const rest = whole % 60;
  return rest ? `${minutes} min ${rest} s` : `${minutes} min`;
}

/** Whether a check's newest run took clearly longer than it typically does: a quarter more,
 * and at least five seconds. */
export function slower(median: number, newest: number): boolean {
  return newest > median * 1.25 && newest - median >= 5;
}

/** The middle of `values`, or nothing when there are none. */
export function median(values: number[]): number | undefined {
  if (!values.length) return undefined;
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)];
}

/** How many of `runs` passed, and that as a whole percentage. */
export function passRate(runs: { passed: boolean }[]): { passed: number; percent: number } {
  const passed = runs.filter((r) => r.passed).length;
  return { passed, percent: runs.length ? Math.round((passed / runs.length) * 100) : 0 };
}
