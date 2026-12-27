// What the page sends the host: JSON from this page with its session, which every write needs.

/** What the host said to a write: its answer, or why it refused. `unsure` when it said neither: it may
 * have taken it, or still take it. */
export type Said<T> = { ok: true; answer: T } | { ok: false; error: string; unsure?: boolean };

/** What a browser sends in all for a page that is gone is 64 KiB; below it, with room for what each
 * ask says beside its pictures. */
export const OUTLIVES = 56 * 1024;

/** The bytes of every write under way, and of those among them that reach the host though the page
 * is gone. */
let sending = 0;
let outliving = 0;

/** The bytes of every write the host has not answered yet. */
export const underWay = () => sending;

/** How many bytes `body` is as JSON. */
export const bytesOf = (body: object) => new TextEncoder().encode(JSON.stringify(body)).length;

/** How long the host has to answer a write, so one that hangs does not hold up what is said after it. */
const ANSWERS_MS = 60_000;

/** Sends `body` to `path` as JSON with the page's session. */
export const post = <T = unknown>(path: string, body: object) => send<T>("POST", path, body);

/** Sends `body` to `path` with `method` as JSON with the page's session. It reaches the host though
 * the page is left meanwhile, unless more is under way than a browser sends for one that is gone. */
export async function send<T = unknown>(method: "POST" | "PATCH" | "DELETE", path: string, body: object): Promise<Said<T>> {
  const bytes = bytesOf(body);
  const outlives = outliving + bytes <= OUTLIVES;
  sending += bytes;
  if (outlives) outliving += bytes;
  try {
    const answer = await fetch(path, {
      method,
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
      signal: AbortSignal.timeout(ANSWERS_MS),
      keepalive: outlives,
    });
    if (answer.ok) return { ok: true, answer: (await answer.json().catch(() => ({}))) as T };
    const refused = (await answer.json().catch(() => ({}))) as { error?: string };
    return { ok: false, error: refused.error ?? `the host answered ${answer.status}`, unsure: answer.status >= 500 };
  } catch {
    return { ok: false, error: "the host could not be reached; try again", unsure: true };
  } finally {
    sending -= bytes;
    if (outlives) outliving -= bytes;
  }
}

/** The error of a write the host refused, if it did. */
export const refusal = (said: Said<unknown>) => (said.ok ? undefined : said.error);
