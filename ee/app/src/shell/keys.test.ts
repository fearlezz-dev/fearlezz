import { describe, expect, test } from "bun:test";
import { placeOf } from "../place";
import { type Pressed, kept, leadsHome, opensPalette } from "./keys";

const press = (key: string, more: Partial<Pressed> = {}): Pressed => ({ key, metaKey: false, ctrlKey: false, altKey: false, defaultPrevented: false, repeat: false, ...more });
const calm = { typing: false, covered: false };

describe("slash", () => {
  const list = placeOf("/repositories");
  test("opens the palette anywhere a person is not typing", () => {
    expect(opensPalette(press("/"), list, calm)).toBe(true);
    expect(opensPalette(press("/"), placeOf("/"), calm)).toBe(true);
    expect(opensPalette(press("/"), list, { ...calm, typing: true })).toBe(false);
    expect(opensPalette(press("/", { ctrlKey: true }), list, calm)).toBe(false);
    expect(opensPalette(press("/", { defaultPrevented: true }), list, calm)).toBe(false);
    expect(opensPalette(press("?"), list, calm)).toBe(false);
  });

  test("does nothing on a share link, which leads nowhere else", () => {
    expect(opensPalette(press("/"), placeOf("/-/share/abc"), calm)).toBe(false);
  });
});

describe("escape", () => {
  test("returns to the overview from every page", () => {
    for (const path of ["/repositories", "/owner/repo", "/owner/repo/pull/3"]) expect(leadsHome(press("Escape"), placeOf(path), calm)).toBe(true);
  });

  test("stays when the overview is shown, or a share link only lets a person look", () => {
    expect(leadsHome(press("Escape"), placeOf("/"), calm)).toBe(false);
    expect(leadsHome(press("Escape"), placeOf("/-/share/abc"), calm)).toBe(false);
  });

  test("first closes what covers the page, leaves a field alone, and never takes a key the page used", () => {
    const list = placeOf("/repositories");
    expect(leadsHome(press("Escape"), list, { ...calm, covered: true })).toBe(false);
    expect(leadsHome(press("Escape"), list, { ...calm, typing: true })).toBe(false);
    expect(leadsHome(press("Escape", { defaultPrevented: true }), list, calm)).toBe(false);
    expect(leadsHome(press("Escape", { metaKey: true }), list, calm)).toBe(false);
    // Held, it may be the press that closed something on the page.
    expect(leadsHome(press("Escape", { repeat: true }), list, calm)).toBe(false);
  });
});

describe("a list", () => {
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
