import { describe, expect, test } from "bun:test";
import { opens } from "./asked";
import type { AskedShownPart, AskedStanding, PictureChange, Run } from "./proof";

const run = (...pictures: [string, PictureChange][]) =>
  ({
    head: "aaa",
    source: { kind: "ci" },
    checks: [{ id: "look", look: { check: "look", items: pictures.map(([name, change]) => ({ name, change, kind: "still" })) } }],
  }) as unknown as Run;
const part = (standing: AskedStanding, ...names: string[]): AskedShownPart => ({ text: "It saves", stands: { standing, links: [] }, pictures: names.map((n) => `look/${n}`) });

describe("the picture a part of what was asked opens", () => {
  test("is the first of its pictures there is something to look at in", () => {
    const here = run(["same.png", "same"], ["new.png", "new"]);
    expect(opens(part("shown", "elsewhere.png", "same.png", "new.png"), here, "aaa")).toBe("look/new.png");
    expect(opens(part("weak", "same.png"), here, "aaa")).toBe("look/same.png");
  });

  test("is none for a look that waits on another leg's picture", () => {
    expect(opens(part("waits", "same.png", "other-leg.png"), run(["same.png", "same"]), "aaa")).toBeUndefined();
  });

  test("is none on another commit, or on a local run, where the part does not stand", () => {
    const here = run(["new.png", "new"]);
    expect(opens(part("shown", "new.png"), here, "bbb")).toBeUndefined();
    expect(opens(part("shown", "new.png"), { ...here, source: { kind: "local", login: "claude" } }, "aaa")).toBeUndefined();
  });
});
