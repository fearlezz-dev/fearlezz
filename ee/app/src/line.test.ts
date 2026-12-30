import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { MOST, inLine, leave, pictureOf, tell, tooMuchToLeave } from "./line";
import type { SaidAsk, Saying } from "./proof";

const yes = (picture: string): Saying => ({ check: "screens", picture, say: "looks_right", key: `${picture} shows` });
const back = (picture: string): Saying => ({ check: "screens", picture, say: "take_back" });
const mine = (picture: string): Saying => ({ ...back(picture), own: true, mine: true });

/** What reached the host, each answered only when the test says. */
type Sent = { path: string; body: SaidAsk; keepalive: boolean; answer: (body?: object, status?: number) => void };
let sent: Sent[] = [];
const real = globalThis.fetch;
beforeEach(() => {
  sent = [];
  globalThis.fetch = ((path: string, init: RequestInit) =>
    new Promise<Response>((done) => {
      const answer = (body: object = { refused: [] }, status = 200) => done(new Response(JSON.stringify(body), { status }));
      sent.push({ path, body: JSON.parse(String(init.body)), keepalive: !!init.keepalive, answer });
    })) as typeof fetch;
});
afterEach(() => {
  globalThis.fetch = real;
});
/** Lets what was answered go on. */
const settle = () => new Promise((done) => setTimeout(done, 0));
const names = (s: Sent) => s.body.said.map((x) => `${x.say === "take_back" ? "undo " : ""}${x.picture}`);

describe("tell", () => {
  test("the first press leaves at once, and those made while it is under way leave together", async () => {
    const all = [tell("r1", [yes("a")])];
    await settle();
    expect(sent.map(names)).toEqual([["a"]]);
    for (let k = 0; k < 99; k++) {
      all.push(tell("r1", [yes(`p${k}`)]));
      if (k % 10 === 0) await settle();
    }
    expect(sent.length).toBe(1);
    sent[0]!.answer();
    await settle();
    expect(sent.length).toBe(2);
    expect(sent[1]!.body.said.length).toBe(99);
    sent[1]!.answer();
    expect((await Promise.all(all)).every((refused) => refused.size === 0)).toBe(true);
    expect(sent.length).toBe(2);
  });

  test("an undo stays behind the looks right it takes back", async () => {
    const first = tell("r1", [yes("a")]);
    await settle();
    const rest = [tell("r1", [back("a")]), tell("r1", [yes("b")]), tell("r1", [back("b")]), tell("r1", [yes("b")])];
    sent[0]!.answer();
    await settle();
    expect(names(sent[1]!)).toEqual(["undo a", "b", "undo b", "b"]);
    sent[1]!.answer();
    await Promise.all([first, ...rest]);
  });

  test("each press hears of its own refusals only", async () => {
    const one = tell("r1", [yes("a"), yes("b")]);
    const two = tell("r1", [yes("c")]);
    await settle();
    expect(sent.length).toBe(1);
    sent[0]!.answer({ refused: [{ at: 1, error: "b shows something else" }] });
    expect([...(await one)]).toEqual([[1, "b shows something else"]]);
    expect((await two).size).toBe(0);
  });

  test("the notes its pictures showed count towards what one ask holds, and a picture is never split", async () => {
    const noted = (picture: string, n: number): Saying => ({ ...yes(picture), notes: Array.from({ length: n }, (_, k) => ({ id: `n${k}`, words: "0123456789abcdef" })) });
    const all = tell("r1", [noted("a", MOST - 2), yes("b"), noted("c", MOST + 5), noted("d", 1)]);
    await settle();
    for (let k = 0; k < 3; k++) {
      sent[k]!.answer(k === 2 ? { refused: [{ at: 0, error: "gone" }] } : undefined);
      await settle();
    }
    expect(sent.map(names)).toEqual([["a", "b"], ["c"], ["d"]]);
    expect([...(await all)]).toEqual([[3, "gone"]]);
  });

  test("a request the host refuses refuses all of it, and what was said after it still goes", async () => {
    const lost = tell("r1", [yes("a"), yes("b")]);
    await settle();
    const later = tell("r1", [yes("c")]);
    sent[0]!.answer({ error: "no write access" }, 403);
    expect([...(await lost).values()]).toEqual(["no write access", "no write access"]);
    await settle();
    sent[1]!.answer();
    expect((await later).size).toBe(0);
  });

  test("a later word on one that got no answer names it, since the host may still take it", async () => {
    const answers = globalThis.fetch;
    let fail = (_: Error) => {};
    globalThis.fetch = ((path: string, init: RequestInit) => {
      void answers(path, init);
      return new Promise((_, no) => (fail = no));
    }) as unknown as typeof fetch;
    const lost = tell("r1", [yes("a")]);
    await settle();
    globalThis.fetch = answers;
    const undone = tell("r1", [back("a")]);
    const other = tell("r2", [yes("a")]);
    fail(new Error("timed out"));
    expect((await lost).size).toBe(1);
    await settle();
    expect(sent[1]!.body.after).toEqual([sent[0]!.body.id!]);
    sent[1]!.answer();
    await undone;
    await settle();
    // The host keeps what is said of a picture of the work, whichever run it was said on.
    expect(sent[2]!.body.after).toEqual([sent[0]!.body.id!]);
    sent[2]!.answer();
    await other;
  });

  test("another run, or everything that was left, is an ask of its own", async () => {
    const all = [tell("r1", [yes("a")]), tell("r2", [yes("a")]), tell("r2", [yes("b"), yes("c")], true), tell("r2", [yes("d")])];
    for (let k = 0; k < 4; k++) {
      await settle();
      expect(sent.length).toBe(k + 1);
      sent[k]!.answer();
    }
    await Promise.all(all);
    expect(sent.map((s) => s.path)).toEqual(["/api/v2/runs/r1/said", ...Array(3).fill("/api/v2/runs/r2/said")]);
    expect(sent.map((s) => !!s.body.rest)).toEqual([false, false, true, false]);
  });

  test("more than one ask holds goes in several, with each refusal in its place", async () => {
    const all = tell("r1", Array.from({ length: MOST + 2 }, (_, k) => yes(`p${k}`)));
    await settle();
    expect(sent[0]!.body.said.length).toBe(MOST);
    sent[0]!.answer();
    await settle();
    expect(names(sent[1]!)).toEqual([`p${MOST}`, `p${MOST + 1}`]);
    sent[1]!.answer({ refused: [{ at: 1, error: "gone" }] });
    expect([...(await all)]).toEqual([[MOST + 1, "gone"]]);
  });
});

describe("inLine", () => {
  test("a note waits for the looks right said before it, and one said after waits for the note", async () => {
    const order: string[] = [];
    const before = tell("r1", [yes("a")]);
    let noted = () => {};
    const note = inLine(() => {
      order.push("note");
      return new Promise<void>((done) => (noted = done));
    });
    const after = tell("r1", [yes("b")]);
    await settle();
    expect(order).toEqual([]);
    sent[0]!.answer();
    await settle();
    expect(order).toEqual(["note"]);
    expect(sent.length).toBe(1);
    noted();
    await note;
    await settle();
    expect(names(sent[1]!)).toEqual(["b"]);
    sent[1]!.answer();
    await Promise.all([before, after]);
  });

  test("one that fails holds up nothing", async () => {
    const failed = inLine(() => Promise.reject(new Error("no")));
    const next = inLine(async () => "yes");
    await expect(failed).rejects.toThrow("no");
    expect(await next).toBe("yes");
  });
});

describe("leaving the page", () => {
  test("what is under way outlives the page too, as far as a browser sends it", async () => {
    const one = tell("r1", [yes("a")]);
    await settle();
    expect(sent[0]!.keepalive).toBe(true);
    // More than a browser sends for a page that is gone still goes, without outliving it.
    const large = tell("r1", Array.from({ length: MOST }, (_, k) => yes(`${"screen".repeat(40)}-${k}`)));
    sent[0]!.answer();
    await settle();
    expect(sent[1]!.keepalive).toBe(false);
    expect(tooMuchToLeave(), "so the page is held while it is under way").toBe(true);
    sent[1]!.answer();
    await Promise.all([one, large]);
    expect(tooMuchToLeave()).toBe(false);
  });

  test("what the browser lets go without a word fits whole, with all an ask says beside its pictures", async () => {
    const many = (tag: string, n: number) => Array.from({ length: n }, (_, k) => yes(`${tag}-${"x".repeat(70)}-${k}`));
    const first = tell("r1", many("a", 130));
    await settle();
    // As much more as may still leave without asking the person to stay, to the byte or two.
    const lots = many("b", 100);
    const more = tell("r1", lots, true);
    for (let step = 16_384; step >= 1; step /= 2) {
      lots[0]!.picture += "x".repeat(step);
      if (tooMuchToLeave()) lots[0]!.picture = lots[0]!.picture.slice(0, -step);
    }
    expect(tooMuchToLeave()).toBe(false);
    leave();
    expect(sent.map((s) => s.keepalive)).toEqual([true, true]);
    for (const s of sent) s.answer();
    await Promise.all([first, more]);
  });

  test("an undo of anyone's word is not lost to a later one of only one's own", async () => {
    const then = await left(() => [tell("r1", [back("a")]), tell("r1", [yes("a"), yes("b")], true), tell("r1", [back("a"), back("b")], true)]);
    expect(then.map((s) => [names(s), !!s.body.rest])).toEqual([[["undo a"], false], [["undo b"], true]]);
  });

  test("of undos of one picture the one that takes back most goes, whichever came last", async () => {
    const everyones = await left(() => [tell("r1", [back("a")]), tell("r1", [yes("a")]), tell("r1", [mine("a")])]);
    expect(everyones.flatMap((s) => s.body.said)).toEqual([back("a")]);
    const later = await left(() => [tell("r1", [mine("a")]), tell("r1", [back("a")])]);
    expect(later.flatMap((s) => s.body.said)).toEqual([back("a")]);
    const own = await left(() => [tell("r1", [mine("a")]), tell("r1", [back("a")], true)]);
    expect(own.map((s) => [s.body.said, !!s.body.rest])).toEqual([[[mine("a")], false]]);
    const all = await left(() => [tell("r1", [back("a")], true), tell("r1", [mine("a")])]);
    expect(all.map((s) => [s.body.said, !!s.body.rest])).toEqual([[[mine("a")], false]]);
  });

  test("a yes and the undo of one's own, both waiting, leave as the undo alone, which names one under way", async () => {
    const then = await left(() => [tell("r1", [yes("fresh")]), tell("r1", [mine("fresh"), mine("first")])]);
    expect(then.flatMap((s) => s.body.said)).toEqual([mine("fresh"), mine("first")]);
    expect(then[0]!.body.after).toEqual([sent[0]!.body.id!]);
  });

  test("a later word on the same picture of another run names what is under way", async () => {
    const then = await left(() => [tell("r1", [back("first")]), tell("r2", [yes("first")])]);
    expect(then.map((s) => s.body.after)).toEqual([[sent[0]!.body.id!], [sent[0]!.body.id!, sent[1]!.body.id!]]);
  });

  /** Leaves with `say` waiting behind an ask under way, and what was then sent. */
  const left = async (say: () => Promise<unknown>[]) => {
    sent = [];
    const all = [tell("r1", [yes("first")])];
    await settle();
    const waits = say();
    leave();
    const then = sent.slice(1);
    for (const s of sent) s.answer();
    await Promise.all([...all, ...waits]);
    return then;
  };

  test("sends what still waits, so nothing said is lost", async () => {
    const then = await left(() => [tell("r1", [yes("b")]), tell("r1", [back("first")])]);
    expect(then.map(names)).toEqual([["b", "undo first"]]);
    expect(then[0]!.keepalive).toBe(true);
  });

  test("of each picture only the last word goes, since asks sent at once may arrive in any order", async () => {
    const then = await left(() => [
      tell("r1", [yes("a"), yes("b"), yes("c")], true),
      tell("r1", [back("a"), back("b")]),
      tell("r1", [yes("b")]),
    ]);
    expect(then.map(names)).toEqual([["c"], ["undo a", "b"]]);
  });

  test("a looks right a later note is on stays unsaid, so it never settles the note", async () => {
    const then = await left(() => [
      tell("r1", [yes("a"), yes("b")]),
      inLine(async () => {}, { on: [pictureOf("r1", "screens", "a")] }),
      tell("r2", [yes("a")]),
    ]);
    expect(then.map(names)).toEqual([["b"], ["a"]]);
  });

  test("a refusal is still of the picture it was said of", async () => {
    const first = tell("r1", [yes("first")]);
    await settle();
    const all = tell("r1", [yes("a"), yes("b"), yes("c")], true);
    const undone = tell("r1", [back("a")]);
    leave();
    sent[0]!.answer();
    sent[1]!.answer({ refused: [{ at: 1, error: "gone" }] });
    sent[2]!.answer();
    expect([...(await all)]).toEqual([[2, "gone"]]);
    await Promise.all([first, undone]);
  });

  test("a later word on what is under way names that ask, so the host keeps it whichever arrives first", async () => {
    let noted: readonly string[] = [];
    const then = await left(() => [
      tell("r1", [yes("b")], true),
      tell("r1", [back("first")]),
      inLine(async (after) => void (noted = after), { on: [pictureOf("r1", "screens", "first")] }),
    ]);
    const under = sent[0]!.body.id;
    expect(under).toBeTruthy();
    expect(then.map((s) => s.body.after)).toEqual([undefined, [under!]]);
    expect(noted).toContain(under!);
    // In turn, nothing has to be named.
    expect(sent[0]!.body.after).toBeUndefined();
  });

  test("a page that comes back names what it sent on leaving, until that is answered", async () => {
    const first = tell("r1", [yes("first")]);
    await settle();
    const waited = tell("r1", [yes("returned")]);
    leave();
    sent[0]!.answer();
    await first;
    await settle();
    const undone = tell("r1", [back("returned")]);
    await settle();
    expect(sent[2]!.body.after).toEqual([sent[1]!.body.id!]);
    sent[1]!.answer();
    sent[2]!.answer();
    await Promise.all([waited, undone]);
    const again = tell("r1", [yes("returned")]);
    await settle();
    expect(sent[3]!.body.after).toBeUndefined();
    sent[3]!.answer();
    await again;
  });

  test("the words of notes that wait count too", async () => {
    const first = tell("r1", [yes("first")]);
    await settle();
    const notes = Array.from({ length: 15 }, () => inLine(async () => {}, { body: { words: "é".repeat(2000) } }));
    expect(tooMuchToLeave()).toBe(true);
    leave();
    sent[0]!.answer();
    await Promise.all([first, ...notes]);
  });

  test("the page is held while more waits than a browser sends for one that is gone", async () => {
    const many = (n: number) => Array.from({ length: n }, (_, k) => ({ ...yes(`${"screen".repeat(20)}-${k}`) }));
    const first = tell("r1", [yes("first")]);
    await settle();
    const few = tell("r1", [yes("a")]);
    expect(tooMuchToLeave()).toBe(false);
    const lots = tell("r1", many(MOST));
    expect(tooMuchToLeave()).toBe(true);
    leave();
    for (const s of sent) s.answer();
    await Promise.all([first, few, lots]);
  });
});
