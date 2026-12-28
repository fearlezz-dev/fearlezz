// Waiting for something the page keeps in signals.

import { createEffect, createRoot } from "solid-js";

/** Resolves once `so` holds, at once when it does. */
export const until = (so: () => boolean) =>
  new Promise<void>((done) =>
    createRoot((dispose) =>
      createEffect(() => {
        if (!so()) return;
        done();
        dispose();
      }),
    ),
  );
