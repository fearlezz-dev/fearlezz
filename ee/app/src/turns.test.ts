import { expect, test } from "bun:test";
import { LEFT, turnsIn } from "./turns";

/** A tab's storage, or a copy of `from`'s, as a browser makes for a copied tab. */
function tab(from: Map<string, string> = new Map()) {
  const kept = new Map(from);
  const storage = {
    getItem: (key: string) => kept.get(key) ?? null,
    setItem: (key: string, value: string) => void kept.set(key, value),
    removeItem: (key: string) => void kept.delete(key),
  } as unknown as Storage;
  return { kept, storage: () => storage };
}

test("a page numbers its saves under a name of its own", () => {
  const { storage } = tab();
  const [one, other] = [turnsIn(storage), turnsIn(storage)];
  const [first, second] = [one.next(), one.next()];
  expect(first).toEqual({ page: expect.stringMatching(/^[0-9a-f]{32}$/), n: 1, after: [] });
  expect(second).toEqual({ ...first, n: 2 });
  expect(other.next().page).not.toBe(first.page);
});

test("a save left without an answer comes too late once the next page saves", () => {
  const { kept, storage } = tab();
  const left = turnsIn(storage);
  const { page } = left.next();
  left.leave(false);
  expect([...kept.values()], "only its name is kept").toEqual([JSON.stringify([page])]);
  const next = turnsIn(storage);
  expect(kept.size, "taken once").toBe(0);
  expect(next.next().after).toEqual([page]);
  // Each save says so until the host took one that did.
  const second = next.next();
  expect(second.after).toEqual([page]);
  next.took(second);
  expect(next.next().after).toEqual([]);
});

test("a page whose last save the host took leaves nothing", () => {
  const { kept, storage } = tab();
  const page = turnsIn(storage);
  page.next();
  page.took(page.next());
  page.leave(false);
  expect(kept.size).toBe(0);
  page.next();
  page.leave(false);
  expect(kept.size, "a newer one may still arrive").toBe(1);
});

test("a page that still has something to send as it goes leaves its name, though its last save was taken", () => {
  const { storage } = tab();
  const left = turnsIn(storage);
  left.took(left.next());
  left.leave(true);
  const { page, n } = left.next();
  expect(n).toBe(2);
  expect(turnsIn(storage).next().after).toEqual([page]);
});

test("pages that save nothing, or whose save got lost, pass on what was left before them", () => {
  const { storage } = tab();
  const first = turnsIn(storage);
  const { page } = first.next();
  first.leave(false);
  turnsIn(storage).leave(false);
  const third = turnsIn(storage);
  const lost = third.next();
  third.leave(false);
  expect(turnsIn(storage).next().after).toEqual([page, lost.page]);
});

test("a tab copied from an open page ends none of its saves, one copied after it ends the same", () => {
  const { kept, storage } = tab();
  const open = turnsIn(storage);
  const { page } = open.next();
  expect(turnsIn(tab(kept).storage).next().after).toEqual([]);
  open.leave(false);
  const [one, copy] = [turnsIn(tab(kept).storage).next(), turnsIn(tab(kept).storage).next()];
  expect([one.after, copy.after]).toEqual([[page], [page]]);
  expect(one.page, "each is a page of its own").not.toBe(copy.page);
});

test("a page shown again after it was put away starts under a new name", () => {
  const { storage } = tab();
  const turns = turnsIn(storage);
  const before = turns.next();
  turns.leave(false);
  turns.start();
  const again = turns.next();
  expect(again).toEqual({ page: expect.not.stringMatching(before.page), n: 1, after: [before.page] });
  // An answer to a save under the old name says nothing of the new one.
  turns.took({ ...before, n: 9 });
  turns.leave(false);
  expect(turnsIn(storage).next().after).toEqual([before.page, again.page]);
});

test("storage that is refused or holds something else leaves the page its own turns", () => {
  const refused = turnsIn(() => {
    throw new Error("no storage here");
  });
  expect(refused.next()).toMatchObject({ n: 1, after: [] });
  refused.leave(false);
  for (const odd of ["{", "7", JSON.stringify(["x", 3])]) expect(turnsIn(tab(new Map([[LEFT, odd]])).storage).next().after).toEqual([]);
});
