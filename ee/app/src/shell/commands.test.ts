import { describe, expect, test } from "bun:test";
import type { Home, Listed } from "../proof";
import { type Entry, Registry, jumps, mending, personal, matching } from "./commands";

const listed = (repository: string, branch: string, number?: number): Listed => ({
  work: { repository, branch, ...(number ? { pull: { number, title: "a new pricing table" } } : {}) },
  path: number ? `/${repository}/pull/${number}` : `/${repository}/work/${branch}`,
  seq: 1,
  active: 1,
  pictures: 0,
  notes: 0,
  weakened: false,
  standing: "none",
  word: "no run yet",
  waits: [],
});

const home: Home = {
  login: "someone",
  asks: [],
  starts: [],
  starts_unread: [],
  unsure: 0,
  finding: false,
  waits: [listed("owner/site", "feat/pricing", 12)],
  mine: [listed("owner/site", "feat/pricing", 12), listed("owner/tool", "fix/queue")],
  repositories: [
    { repository: "owner/site", waiting: 1, failing: 0, active: 1 },
    { repository: "owner/tool", waiting: 0, failing: 0, active: 1 },
  ],
};

const entry = (id: string, title: string, more: Partial<Omit<Entry, "stays" | "run">> = {}): Entry => ({ id, kind: "command", title, run: () => {}, ...more });
const titles = (entries: Entry[]) => entries.map((e) => e.title);

describe("the palette's jumps", () => {
  test("lead to each page, each work that waits or is the person's, once, and each repository", () => {
    const went: string[] = [];
    const all = jumps(home, (path) => went.push(path));
    expect(all.map((e) => [e.kind, e.title])).toEqual([
      ["page", "Needs you"],
      ["page", "Repositories"],
      ["page", "Settings"],
      ["work", "feat/pricing"],
      ["work", "fix/queue"],
      ["repository", "owner/site"],
      ["repository", "owner/tool"],
    ]);
    for (const e of all) e.run();
    expect(went).toEqual(["/", "/repositories", "/settings", "/owner/site/pull/12", "/owner/tool/work/fix/queue", "/owner/site", "/owner/tool"]);
  });

  test("with nobody signed in, only the pages", () => {
    expect(titles(jumps(undefined, () => {}))).toEqual(["Needs you", "Repositories", "Settings"]);
  });

  test("a work says its repository and pull request, so a search finds it by either", () => {
    const pricing = jumps(home, () => {}).find((e) => e.title === "feat/pricing")!;
    expect(pricing.detail).toBe("owner/site #12");
    expect(titles(matching([pricing], "#12"))).toEqual(["feat/pricing"]);
    expect(titles(matching([pricing], "pricing table"))).toEqual(["feat/pricing"]);
  });
});

describe("the palette and who is signed in", () => {
  const went: string[] = [];
  const go = (path: string) => void went.push(path);
  const again = async () => {};
  const elsewhere = async () => "";

  test("settings are found by their name and by their command", () => {
    const pages = jumps(home, go);
    expect(titles(matching(pages, "sett"))).toEqual(["Settings"]);
    expect(titles(matching(pages, "/settings"))).toEqual(["Settings"]);
  });

  test("signed out, it offers a sign in that leads back to this page, and commands say why not", () => {
    const [signIn, ...rest] = mending({ kind: "signed-out" }, "/owner/site/pull/12", go, again);
    expect([signIn!.title, rest.length]).toEqual(["Sign in", 0]);
    signIn!.run();
    expect(went.pop()).toBe("/login?next=%2Fowner%2Fsite%2Fpull%2F12");
    // Nor back to where a sign in that did not finish was left: that page has nothing to show then.
    mending({ kind: "signed-out" }, "/callback", go, again)[0]!.run();
    expect(went.pop()).toBe("/login?next=%2F");
    // An address that is no well formed path still leads back to itself.
    mending({ kind: "signed-out" }, "/owner/site?q=50%", go, again)[0]!.run();
    expect(went.pop()).toBe("/login?next=%2Fowner%2Fsite%3Fq%3D50%25");
    expect(new Set(personal({ kind: "signed-out" }, go, elsewhere).map((e) => e.why))).toEqual(new Set(["Sign in first."]));
  });

  test("when the host could not say who is signed in, it offers to try again and never says to sign in", () => {
    const failed = { kind: "failed", why: "The host could not be reached; try again." } as const;
    expect(titles(mending(failed, "/settings", go, again))).toEqual(["Try again"]);
    expect(personal(failed, go, elsewhere).some((e) => e.why)).toBe(false);
  });

  test("signed in, nothing is to mend", () => {
    expect(mending({ kind: "home", home }, "/settings", go, again)).toEqual([]);
    expect(personal({ kind: "home", home }, go, elsewhere).some((e) => e.why)).toBe(false);
  });

  test("before the host answered, it says nothing of it", () => {
    expect(mending(undefined, "/settings", go, again)).toEqual([]);
    expect(personal(undefined, go, elsewhere)).toEqual([]);
  });
});

describe("the palette's commands", () => {
  test("a page adds its commands and takes them away again", () => {
    const registry = new Registry();
    const first = registry.add(entry("a", "Copy the link"));
    const second = registry.add(entry("b", "Ask all for status"), entry("c", "Check again"));
    expect(titles(registry.list())).toEqual(["Copy the link", "Ask all for status", "Check again"]);
    second();
    expect(titles(registry.list())).toEqual(["Copy the link"]);
    first();
    expect(registry.list()).toEqual([]);
  });

  test("an id added again replaces the earlier command, so a page shown twice lists it once", () => {
    const registry = new Registry();
    registry.add(entry("a", "Old words"));
    registry.add(entry("a", "New words"));
    expect(titles(registry.list())).toEqual(["New words"]);
  });
});

describe("typing filters the palette", () => {
  const entries = [
    entry("1", "Board", { kind: "page" }),
    entry("2", "Overview", { kind: "page" }),
    entry("3", "owner/board-games", { kind: "repository" }),
    entry("4", "Copy the link to this page"),
    entry("5", "feat/blueprint", { kind: "work", detail: "owner/site #129" }),
  ];

  test("nothing typed lists everything in its order", () => {
    expect(matching(entries, "  ")).toEqual(entries);
  });

  test("every word typed must appear, in any case and order", () => {
    expect(titles(matching(entries, "LINK copy"))).toEqual(["Copy the link to this page"]);
    expect(titles(matching(entries, "site 129"))).toEqual(["feat/blueprint"]);
    expect(matching(entries, "nothing like it")).toEqual([]);
  });

  test("a title that starts with what is typed comes first, then one that holds it, then the rest", () => {
    expect(titles(matching(entries, "bo"))).toEqual(["Board", "owner/board-games"]);
    expect(titles(matching(entries, "o"))).toEqual(["Overview", "owner/board-games", "Board", "Copy the link to this page", "feat/blueprint"]);
  });
});
