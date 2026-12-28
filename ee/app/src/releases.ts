// A repository's published releases, as the host lists them (`GET
// /api/v2/releases/<owner>/<repo>`, ee/host/src/releases.rs). The host leaves drafts out.

/** A published release; `published` in seconds since the epoch, `name` its tag when it has no
 * name of its own, `url` its page on GitHub. */
export type Release = { tag: string; name: string; published: number; prerelease: boolean; url: string };

/** What the host answers: at most ten, the last published first, and whether there are `more`, or that GitHub does
 * not show them to the app. */
export type Releases = { kind: "listed"; releases: Release[]; more: boolean } | { kind: "unavailable" };

export async function releasesOf(repository: string): Promise<Releases> {
  const answer = await fetch(`/api/v2/releases/${repository}`, { credentials: "same-origin" });
  if (!answer.ok) throw new Error(`the host answered ${answer.status}`);
  return (await answer.json()) as Releases;
}
