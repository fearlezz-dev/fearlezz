import { describe, expect, test } from "bun:test";
import { type Admin, agoShort, allClear, cannot, checkedLine, label, nextTry, owedCount, span, stuckLine } from "./admin";
import { placeOf } from "./place";
import { sectionOfKey } from "./repository";

const empty: Admin = {
  role: "write",
  stuck: [],
  weaker: [],
  owed: { check_runs: 0, comments: 0, tried_at: null, error: null, next_at: null, blocked: [] },
  roles: null,
  swept: { at: null, open: 0 },
};

describe("the admin section's words", () => {
  test("a span is written without a space, days in words", () => {
    expect(span(42)).toBe("42s");
    expect(span(41 * 60 + 5)).toBe("41m");
    expect(span(3 * 3600)).toBe("3h");
    expect(span(86400)).toBe("1 day");
    expect(span(26 * 86400)).toBe("26 days");
    expect(agoShort(10)).toBe("just now");
    expect(agoShort(180)).toBe("3m ago");
  });

  test("a stuck work says its cause, when GitHub said its CI ended, and that nothing came since", () => {
    const stuck = { cause: "proving" as const, since: 1000, said: "Review still says CI is proving, though GitHub says the proof workflow ended" };
    expect(stuckLine(stuck, 1000 + 41 * 60)).toBe(
      "Review still says CI is proving · the proof job ended 41m ago · nothing heard since",
    );
  });

  test("a row names its pull request with its title, else its branch", () => {
    expect(label({ path: "/o/r/pull/142", branch: "b", pull: 142, title: "Save the profile" })).toBe("pull 142 · Save the profile");
    expect(label({ path: "/o/r/work/b", branch: "feat/b", title: "" })).toBe("feat/b");
  });

  test("what is owed is counted by kind, with its next try", () => {
    const owed = { ...empty.owed, check_runs: 2, comments: 1, next_at: 1120 };
    expect(owedCount(owed)).toBe("2 check runs, 1 comment");
    expect(nextTry(owed, 1000)).toBe("next try in 2m, by itself");
    expect(nextTry(owed, 1200)).toBe("next try now, by itself");
    expect(allClear({ ...empty, owed })).toBe(false);
    expect(allClear(empty)).toBe(true);
  });

  test("a tool a person may not use says why", () => {
    expect(cannot("write", "write")).toBeUndefined();
    expect(cannot("read", "write")).toBe("Needs write access on GitHub.");
    expect(cannot("write", "admin")).toBe("Needs admin rights on GitHub.");
    expect(cannot("admin", "admin")).toBeUndefined();
    expect(cannot(undefined, "write")).toContain("Sign in");
  });

  test("Check again's result is marked by what review stands at now", () => {
    expect(checkedLine("waits", undefined)).toMatchObject({ mark: "proof passed", tone: "ok" });
    expect(checkedLine("failed", undefined).tone).toBe("pen");
    expect(checkedLine("running", undefined).tone).toBe("quiet");
    expect(checkedLine("running", { cause: "proving", since: 0, said: "Stuck" })).toMatchObject({ mark: "still stuck", tone: "pen" });
  });

  test("key 6 jumps to the admin section, and /settings is a page of its own", () => {
    expect(sectionOfKey("6")).toBe("admin");
    expect(placeOf("/settings")).toEqual({ kind: "settings" });
  });
});
