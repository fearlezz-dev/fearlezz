import { describe, expect, test } from "bun:test";
import { placeOf } from "../place";
import { type Pressed, kept, leadsHome, moveOf, opensPalette, stepped } from "./keys";

const press = (key: string, more: Partial<Pressed> = {}): Pressed => ({ key, metaKey: false, ctrlKey: false, altKey: false, defaultPrevented: false, ...more });
const calm = { typing: false, covered: false };

describe("slash", () => {
  const board = placeOf("/board");
  test("opens the palette anywhere a person is not typing", () => {
    expect(opensPalette(press("/"), board, calm)).toBe(true);
    expect(opensPalette(press("/"), placeOf("/"), calm)).toBe(true);
    expect(opensPalette(press("/"), board, { ...calm, typing: true })).toBe(false);
    expect(opensPalette(press("/", { ctrlKey: true }), board, calm)).toBe(false);
    expect(opensPalette(press("/", { defaultPrevented: true }), board, calm)).toBe(false);
    expect(opensPalette(press("?"), board, calm)).toBe(false);
  });

  test("does nothing on a share link, which leads nowhere else", () => {
    expect(opensPalette(press("/"), placeOf("/-/share/abc"), calm)).toBe(false);
  });
});

describe("escape", () => {
  test("returns to the overview from every page", () => {
    for (const path of ["/board", "/owner/repo", "/owner/repo/pull/3"]) expect(leadsHome(press("Escape"), placeOf(path), calm)).toBe(true);
  });

  test("stays when the overview is shown, or a share link only lets a person look", () => {
    expect(leadsHome(press("Escape"), placeOf("/"), calm)).toBe(false);
    expect(leadsHome(press("Escape"), placeOf("/-/share/abc"), calm)).toBe(false);
  });

  test("first closes what covers the page, leaves a field alone, and never takes a key the page used", () => {
    const board = placeOf("/board");
    expect(leadsHome(press("Escape"), board, { ...calm, covered: true })).toBe(false);
    expect(leadsHome(press("Escape"), board, { ...calm, typing: true })).toBe(false);
    expect(leadsHome(press("Escape", { defaultPrevented: true }), board, calm)).toBe(false);
    expect(leadsHome(press("Escape", { metaKey: true }), board, calm)).toBe(false);
  });
});

describe("a sidebar", () => {
  test("j, k and the arrows move its current item, within its ends", () => {
    expect([moveOf("j"), moveOf("ArrowDown"), moveOf("k"), moveOf("ArrowUp"), moveOf("x")]).toEqual([1, 1, -1, -1, undefined]);
    expect(stepped(0, 1, 3)).toBe(1);
    expect(stepped(2, 1, 3)).toBe(2);
    expect(stepped(0, -1, 3)).toBe(0);
    expect(stepped(-1, 1, 3)).toBe(0);
    expect(stepped(0, 1, 0)).toBe(-1);
  });

  test("scrolls only as far as keeps its current item in view", () => {
    const view = { top: 100, height: 300 };
    // Already in view: it stays.
    expect(kept(view, { top: 150, height: 40 })).toBe(100);
    // Below: the item's bottom meets the view's bottom.
    expect(kept(view, { top: 420, height: 40 })).toBe(160);
    // Above: the item's top meets the view's top.
    expect(kept(view, { top: 60, height: 40 })).toBe(60);
    // Taller than the view: its top shows.
    expect(kept(view, { top: 500, height: 400 })).toBe(500);
  });

  test("keeps a margin of room around the current item when it can", () => {
    expect(kept({ top: 100, height: 300 }, { top: 420, height: 40 }, 24)).toBe(184);
    expect(kept({ top: 100, height: 300 }, { top: 30, height: 40 }, 24)).toBe(6);
    expect(kept({ top: 0, height: 300 }, { top: 10, height: 40 }, 24)).toBe(0);
  });
});
