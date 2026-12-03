// The story the landing page's scene tells, step by step: agents work, S asks one and it
// answers, it proves its work, it shows what changed, it needs you, Enter accepts and merges.
// Without motion it holds on the step that shows both halves at once.

export const STEPS = ["work", "ask", "prove", "changed", "needs", "merge"] as const;
export type Step = (typeof STEPS)[number];

/** How long each step shows. */
export const STEP_MS = 3200;

/** The step a scene without motion holds on. */
export const STILL: Step = "needs";

/** The step after `step`; after the last the story starts over. */
export const after = (step: Step): Step => STEPS[(STEPS.indexOf(step) + 1) % STEPS.length]!;

/** Whether `now` has reached `step`. */
export const reached = (now: Step, step: Step) => STEPS.indexOf(now) >= STEPS.indexOf(step);
