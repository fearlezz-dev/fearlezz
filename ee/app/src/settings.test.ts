import { describe, expect, test } from "bun:test";
import { cliWords, sessionEnds, shareWords, shareWork } from "./settings";

const DAY = 86400;

describe("the settings page's words", () => {
  test("this browser says when it ends", () => {
    expect(sessionEnds(1000 + 8 * 3600, 1000)).toBe("ends after 8h");
  });

  test("a CLI says when it was used, and once quiet, when it ends", () => {
    expect(cliWords({ id: 1, used: 0, ends: 30 * DAY }, 3 * 3600)).toBe("used 3h ago");
    expect(cliWords({ id: 1, used: 0, ends: 30 * DAY }, 26 * DAY)).toBe("quiet 26 days, ends in 4 days");
  });

  test("a share says when it was made and how often it was opened", () => {
    const share = { id: "s", repository: "o/r", branch: "b", pull: 142, title: "Save", path: "/o/r/pull/142", made_at: 0, opened: 0, opened_at: null };
    expect(shareWork(share)).toBe("pull 142 · Save");
    expect(shareWords(share, 2 * DAY)).toBe("made 2 days ago · not opened yet");
    expect(shareWords({ ...share, opened: 3, opened_at: DAY }, 2 * DAY)).toBe("made 2 days ago · opened 3 times, last 1 day ago");
  });
});
