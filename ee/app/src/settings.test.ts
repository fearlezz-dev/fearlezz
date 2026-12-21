import { describe, expect, test } from "bun:test";
import { cliName, cliWords, sessionEnds, shareWords, shareWork } from "./settings";

const DAY = 86400;

describe("the settings page's words", () => {
  test("this browser says when it ends", () => {
    expect(sessionEnds(1000 + 8 * 3600, 1000)).toBe("ends after 8h");
  });

  test("a CLI says when it was used, and once quiet, when it ends", () => {
    const cli = { id: 1, used: 0, ends: 30 * DAY, signed_in: null, client: null };
    expect(cliWords(cli, 3 * 3600)).toBe("used 3h ago");
    expect(cliWords(cli, 26 * DAY)).toBe("quiet 26 days, ends in 4 days");
  });

  test("two CLIs tell apart by which Fearlezz signed in and when", () => {
    const cli = { id: 1, used: 12 * DAY - 3 * 3600, ends: 42 * DAY, signed_in: 0, client: "fearlezz 0.9.1" };
    expect(cliName(cli)).toBe("fearlezz 0.9.1");
    expect(cliWords(cli, 12 * DAY)).toBe("signed in 12 days ago · used 3h ago");
    expect(cliName({ ...cli, client: null })).toBe("fearlezz");
  });

  test("a share says when it was made and how often it was opened", () => {
    const share = { id: "s", hidden: false as const, repository: "o/r", branch: "b", pull: 142, title: "Save", path: "/o/r/pull/142", made_at: 0, opened: 0, opened_at: null };
    expect(shareWork(share)).toBe("pull 142 · Save");
    expect(shareWords(share, 2 * DAY)).toBe("made 2 days ago · not opened yet");
    expect(shareWords({ ...share, opened: 3, opened_at: DAY }, 2 * DAY)).toBe("made 2 days ago · opened 3 times, last 1 day ago");
  });

  test("a share of a repository the person can no longer see names nothing of it", () => {
    const hidden = { id: "s", hidden: true as const, made_at: 0, opened: 1, opened_at: DAY };
    expect(shareWork(hidden)).toBe("repository you can no longer see");
    expect(shareWords(hidden, 2 * DAY)).toBe("made 2 days ago · opened once, last 1 day ago");
  });
});
