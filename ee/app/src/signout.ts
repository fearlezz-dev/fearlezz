// Signing this browser out. Push here is turned off first, on the host and in the browser, so a
// person who signs in on the same browser next never sees the asks of the one who left.

import { post } from "./api";
import { idOf } from "./push";

/** Turns push off in this browser, then signs it out. A push that cannot be turned off never
 * keeps the browser signed in. */
export async function signOutHere(): Promise<void> {
  try {
    const registration = await navigator.serviceWorker?.getRegistration("/");
    const subscription = await registration?.pushManager?.getSubscription();
    if (subscription) {
      await post(`/api/track/v1/push/browsers/${await idOf(subscription.endpoint)}/off`, {});
      await subscription.unsubscribe();
    }
  } catch {
    // Signing out goes on without it.
  }
  location.assign("/logout");
}
