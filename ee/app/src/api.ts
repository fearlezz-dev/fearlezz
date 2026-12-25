// What the page sends the host: JSON from this page with its session, which every write needs.

/** What the host said to a write: its answer, or why it refused with the status it answered; one
 * that never reached it has none. */
export type Said<T> = { ok: true; answer: T } | { ok: false; error: string; status?: number };

/** Sends `body` to `path` as JSON with the page's session. */
export const post = <T = unknown>(path: string, body: object) => send<T>("POST", path, body);

/** Sends `body` to `path` with `method` as JSON with the page's session. */
export async function send<T = unknown>(method: "POST" | "PATCH" | "DELETE", path: string, body: object): Promise<Said<T>> {
  try {
    const answer = await fetch(path, {
      method,
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    });
    if (answer.ok) return { ok: true, answer: (await answer.json().catch(() => ({}))) as T };
    const refused = (await answer.json().catch(() => ({}))) as { error?: string };
    return { ok: false, error: refused.error ?? `the host answered ${answer.status}`, status: answer.status };
  } catch {
    return { ok: false, error: "the host could not be reached; try again" };
  }
}

/** Whether a write failed since nobody is signed in on this page any more. */
export const signedOut = (said: Said<unknown>) => !said.ok && said.status === 401;

/** Whether what a write takes away is gone, by this write or, as the host then says, before it. */
export const isGone = (said: Said<unknown>) => said.ok || said.status === 404;

/** The error of a write the host refused, if it did. */
export const refusal = (said: Said<unknown>) => (said.ok ? undefined : said.error);
