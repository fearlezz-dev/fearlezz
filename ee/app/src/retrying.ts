// Trying again to load what failed, which says how it went each time, also when it fails the same
// way.

import { createSignal } from "solid-js";

/** `again` does `load` once more, one at a time, and `went` says how that is going or that it
 * `failed` again; nothing before the first time and once it loaded. */
export function retrying(load: () => Promise<unknown>, failed: () => boolean) {
  const [at, setAt] = createSignal<"trying" | "failed">();
  const again = async () => {
    if (at() === "trying") return;
    setAt("trying");
    await load();
    setAt(failed() ? "failed" : undefined);
  };
  const went = () => {
    if (at() === "trying") return "Trying again.";
    return at() === "failed" ? "Still not loaded. Try again in a moment." : undefined;
  };
  return { again, went };
}
