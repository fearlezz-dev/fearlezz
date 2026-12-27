// The checks of a run that failed.

import type { Check, Run } from "./proof";

/** The run's failed checks, in its order. */
export const failedOf = (run: Run): Check[] => run.checks.flatMap((c) => (c.entry?.outcome === "failed" ? [c.entry] : []));
