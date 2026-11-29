// How the Health tab and the landing page word a check's times.

/** Seconds as people read a check's time. */
export function took(seconds: number): string {
  if (seconds < 1) return "under 1 s";
  if (seconds < 60) return `${Math.round(seconds)} s`;
  const minutes = Math.floor(seconds / 60);
  const rest = Math.round(seconds % 60);
  return rest ? `${minutes} min ${rest} s` : `${minutes} min`;
}

/** Whether a check's newest run took clearly longer than it typically does: a quarter more,
 * and at least five seconds. */
export function slower(median: number, newest: number): boolean {
  return newest > median * 1.25 && newest - median >= 5;
}
