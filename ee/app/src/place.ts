// Which page the app is on, from its path: the home page (what needs the person, or the landing
// for anyone else), the person's board of efforts and agent sessions, what happened to their
// efforts recently, an effort's page, the list
// of their works and repositories, their settings, a repository's page, a work's page, or a
// work's page through a share link, which only views.

import type { Work } from "./proof";

export type Place =
  | { kind: "home" }
  | { kind: "board" }
  | { kind: "recent" }
  | { kind: "effort"; id: number }
  | { kind: "repositories" }
  | { kind: "settings" }
  | { kind: "repository"; repository: string } | { kind: "share"; token: string } | { kind: "work" };

export function placeOf(path: string): Place {
  const parts = path.split("/").filter((p) => p !== "");
  if (parts.length === 0) return { kind: "home" };
  // A path of one part names no repository: `/board` is free.
  if (parts.length === 1 && parts[0] === "board") return { kind: "board" };
  if (parts.length === 1 && parts[0] === "recent") return { kind: "recent" };
  if (parts.length === 1 && parts[0] === "settings") return { kind: "settings" };
  if (parts.length === 1 && parts[0] === "repositories") return { kind: "repositories" };
  if (parts.length === 3 && parts[0] === "-" && parts[1] === "efforts" && /^\d+$/.test(parts[2]!)) return { kind: "effort", id: Number(parts[2]) };
  // A GitHub owner never starts with a dash, so `/-/` names no repository.
  if (parts.length === 3 && parts[0] === "-" && parts[1] === "share") return { kind: "share", token: parts[2]! };
  if (parts.length === 2) return { kind: "repository", repository: parts.map(decodeURIComponent).join("/") };
  return { kind: "work" };
}

/** The token of the share link this page is opened through, if any. */
export function sharedBy(path: string): string | undefined {
  const place = placeOf(path);
  return place.kind === "share" ? place.token : undefined;
}

/** A work's own page, by its pull request once it has one, else its branch (each segment
 * escaped), as the host builds it; a share's sign in leads there. */
export function pageOf(work: Work): string {
  if (work.pull) return `/${work.repository}/pull/${work.pull.number}`;
  return `/${work.repository}/work/${work.branch.split("/").map(encodeURIComponent).join("/")}`;
}
