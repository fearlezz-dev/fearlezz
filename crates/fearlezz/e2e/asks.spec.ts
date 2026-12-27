// What a person may count on while they answer: what they judge is left alone, the keyboard and a
// small screen are enough, and the spot they mark can be seen. Each test runs on every screen of
// playwright.config.ts.
import { readFileSync } from "node:fs";
import { type Asks, expect, test } from "./gate";
import { type Box, type Colour, contrast, pixels, png, visible } from "./picture";

const LONG = `Is this the right direction? ${"The name moved above the button and the list stayed below it. ".repeat(14)}`;
const SILENT = "The agent's machine does not answer. The question may be over.";

/** A picture of 240 by 180 in one colour. */
const flat = (colour: Colour) => png(240, 180, () => colour);
const PINK: Colour = [209, 31, 104]; // The pencil that marks a spot, in light.
const ROSE: Colour = [255, 140, 190]; // The same in dark, and in light too near to both the pencil and its halo.

/** What a screenshot shows of the app or picture, without its rim, where the dashed edge of pointing lies. */
async function look(asks: Asks): Promise<Buffer> {
  const box = await asks.at(asks.shown);
  const bar = await asks.at(asks.band);
  const rim = 8;
  const height = Math.min(box.y + box.height, bar.y) - box.y - 2 * rim;
  return asks.page.screenshot({ clip: { x: box.x + rim, y: box.y + rim, width: box.width - 2 * rim, height } });
}

test("the app keeps its size and place while a person points", async ({ asks, app }) => {
  await asks.open("Is this the right direction?", app);
  const before = await asks.at(asks.shown);
  const stays = async (when: string) => {
    await asks.drawn();
    expect(await asks.at(asks.shown), when).toEqual(before);
    expect(before.y + before.height, `${when}: the bar covers nothing of it`).toBeLessThanOrEqual((await asks.at(asks.band)).y);
  };
  await stays("asked");
  await asks.point.click();
  await stays("pointing");
  await asks.drag({ x: 30, y: 60, width: 120, height: 60 });
  await stays("dragging");
  await asks.page.mouse.up();
  await stays("writing");
  // What the page has to say meanwhile waits, since a taller bar would push the app up.
  const answers = await asks.silence();
  await asks.page.waitForEvent("requestfailed", (request) => request.url().endsWith("/question"));
  await stays("the gate went silent");
  await expect(asks.said).toHaveText("");
  await asks.page.keyboard.press("Escape");
  await expect(asks.said).toHaveText(SILENT);
  await answers();
  await expect(asks.said).toHaveText("");
  await stays("back");
});

test("the app looks the same while a person points and after", async ({ asks, app }) => {
  await asks.open("Is this the right direction?", app);
  const inside = asks.shown.contentFrame();
  await inside.getByLabel("Name").fill("Another order");
  await inside.locator("html").evaluate((html) => html.ownerDocument.defaultView!.scrollTo(0, 300));
  await asks.point.focus(); // So no caret or focus of the app's own comes and goes.
  await asks.drawn();
  const before = await look(asks);
  // What is said after may make the bar taller, so then only the top is compared.
  const { width } = await asks.at(asks.shown);
  const top = () => asks.page.screenshot({ clip: { x: 8, y: 8, width: Math.floor(width) - 16, height: 160 } });
  const topBefore = await top();
  await asks.point.click();
  await asks.drawn();
  expect(await look(asks), "pointing").toEqual(before);
  await asks.whole.click();
  await asks.words.fill("The name is too close.");
  await asks.page.keyboard.press("ControlOrMeta+Enter");
  await expect(asks.said).toHaveText(/^Sent to the agent\. /);
  await asks.drawn();
  await expect(inside.getByLabel("Name")).toHaveValue("Another order");
  expect(await inside.locator("html").evaluate((html) => html.ownerDocument.defaultView!.scrollY)).toBe(300);
  const { height } = await asks.at(asks.shown);
  expect(height, "the part compared is all of the app").toBeGreaterThanOrEqual(168);
  expect(await top(), "after").toEqual(topBefore);
});

test("a picture keeps its size and colours while a person points", async ({ asks }) => {
  const colours: Colour[] = [[255, 255, 255], [0, 0, 0], PINK, [18, 53, 122], [34, 187, 102], [119, 119, 119]];
  const tile = (x: number, y: number) => colours[Math.floor(y / 90) * 3 + Math.floor(x / 80)]!;
  await asks.open("And this picture?", png(240, 180, tile));
  const before = await asks.at(asks.shown);
  expect([before.width, before.height]).toEqual([240, 180]);
  const scale = await asks.page.evaluate(() => devicePixelRatio);
  const same = async (when: string) => {
    await asks.drawn();
    expect(await asks.at(asks.shown), when).toEqual(before);
    const image = await asks.page.screenshot();
    for (const [x, y] of [[40, 45], [120, 45], [200, 45], [40, 135], [120, 135], [200, 135]] as const) {
      const at = { x: Math.round((before.x + x) * scale), y: Math.round((before.y + y) * scale), width: 1, height: 1 };
      expect((await pixels(asks.page, image, at))[0]![0], `${when}: the tile at ${x}, ${y}`).toEqual(tile(x, y));
    }
  };
  await same("asked");
  await asks.point.click();
  await same("pointing");
  await asks.page.keyboard.press("Escape");
  await same("back");
});

test("the keyboard alone points, writes, sends and says yes", async ({ asks, app }) => {
  await asks.open("Is this the right direction?", app);
  const { keyboard } = asks.page;
  const unfocused = await asks.band.screenshot();
  await keyboard.press("Tab");
  await expect(asks.point, "the question comes before the app").toBeFocused();
  expect(await asks.band.screenshot(), "the focus can be seen").not.toEqual(unfocused);
  await keyboard.press("Enter");
  await expect(asks.whole).toBeFocused();
  await keyboard.press("Escape");
  await expect(asks.point).toBeFocused();
  await keyboard.press("Enter");
  await keyboard.press("Enter");
  await expect(asks.words).toBeFocused();
  // The app lies covered, so Tab must not lead into it.
  for (let i = 0; i < 6; i++) {
    await keyboard.press("Tab");
    expect(await asks.page.evaluate(() => document.activeElement?.tagName)).not.toBe("IFRAME");
  }
  await asks.words.focus();
  await keyboard.type("The name is too close to the button.");
  await keyboard.press("Escape");
  await expect(asks.note).toBeHidden();
  await expect(asks.point).toBeFocused();
  await keyboard.press("Enter");
  await keyboard.press("Enter");
  await expect(asks.words, "what was cancelled is gone").toHaveValue("");
  await keyboard.type("The total is hard to find.");
  await keyboard.press("ControlOrMeta+Enter");
  await expect(asks.said).toHaveText("Sent to the agent. Point at more, or keep looking.");
  const notes = asks.agent.notes();
  expect(notes).toContain("The total is hard to find.");
  expect(notes).not.toContain("too close to the button");
  await expect(asks.point).toBeFocused();
  await keyboard.press("Tab");
  await keyboard.press("Enter");
  await expect(asks.said).toHaveText("You said yes. The agent goes on.");
});

test("everything stays in reach on the screen, also with a long question", async ({ asks, app }) => {
  await asks.open(LONG, app);
  const screen = asks.page.viewportSize()!;
  const reach = async (when: string) => {
    await asks.drawn();
    const buttons = await asks.page.getByRole("button").all();
    expect(buttons.length, when).toBeGreaterThanOrEqual(2);
    for (const part of [...buttons, ...((await asks.note.isVisible()) ? [asks.note] : [])]) {
      const { x, y, width, height } = await asks.at(part);
      const name = `${when}: ${await part.textContent()}`;
      expect(Math.min(width, height), `${name} is big enough for a thumb`).toBeGreaterThanOrEqual(44);
      expect(Math.min(x, y, screen.width - x - width, screen.height - y - height), `${name} is on the screen`).toBeGreaterThanOrEqual(0);
    }
    expect(await asks.page.evaluate(() => document.documentElement.scrollWidth - innerWidth), `${when}: nothing scrolls sideways`).toBeLessThanOrEqual(0);
    const left = await asks.at(asks.shown);
    expect(left.y + left.height, `${when}: the bar covers nothing of the app`).toBeLessThanOrEqual((await asks.at(asks.band)).y);
    expect(left.height, `${when}: enough of the app is left to judge it`).toBeGreaterThanOrEqual(screen.height / 4);
  };
  await reach("asked");
  await asks.point.click();
  await reach("pointing");
  await asks.whole.click();
  await reach("writing");
});

for (const scheme of ["light", "dark", "forced"] as const) {
  test(`a mark can be seen on any colour, ${scheme}`, async ({ asks }) => {
    await asks.page.emulateMedia(scheme === "forced" ? { forcedColors: "active" } : { colorScheme: scheme });
    // The pencil's own pinks among them, where the line alone would be lost, and a grey
    // that the dark pencil is not 3:1 on, so its black halo has to be.
    const grounds: Colour[] = [[255, 255, 255], [0, 0, 0], PINK, ROSE, [96, 96, 96]];
    const scale = await asks.page.evaluate(() => devicePixelRatio);
    for (const [i, ground] of grounds.entries()) {
      const question = `Colour ${i + 1}?`;
      if (i === 0) await asks.open(question, flat(ground));
      else {
        asks.agent.ask(question, flat(ground));
        await expect(asks.band).toContainText(question);
      }
      await asks.point.click();
      const area = { x: 40, y: 40, width: 140, height: 80 };
      await asks.drag(area);
      const shown = await asks.at(asks.shown);
      const mark = await asks.at(asks.mark);
      for (const side of ["x", "y"] as const) expect(Math.abs(mark[side] - shown[side] - area[side])).toBeLessThan(1);
      for (const side of ["width", "height"] as const) expect(Math.abs(mark[side] - area[side])).toBeLessThan(1);
      const share = await visible(asks.page, await asks.page.screenshot(), mark, scale, ground);
      expect(share, `on ${ground}`).toBeGreaterThan(0.9);
      await asks.page.mouse.up();
      await expect(asks.words).toBeFocused();
      const note = await asks.at(asks.note);
      expect(note.y, "the note leaves the mark in sight").toBeGreaterThanOrEqual(mark.y + mark.height);
      await asks.page.keyboard.press("Escape");
    }
  });
}

test("a mark stays on its spot and inside the picture", async ({ asks }) => {
  // Taller than every screen, so it scrolls.
  await asks.open("And this picture?", png(240, 1400, (_, y) => (y % 40 < 20 ? [255, 255, 255] : [200, 220, 240])));
  const off = async (): Promise<Box> => {
    await asks.drawn();
    const [mark, shown] = [await asks.at(asks.mark), await asks.at(asks.shown)];
    return { x: mark.x - shown.x, y: mark.y - shown.y, width: mark.width, height: mark.height };
  };
  const near = (now: Box, was: Box, when: string) => {
    for (const side of ["x", "y", "width", "height"] as const) expect(Math.abs(now[side] - was[side]), `${when}: ${side}`).toBeLessThan(1);
  };
  await asks.point.click();
  await asks.drag({ x: 40, y: 60, width: 120, height: 60 });
  await asks.page.mouse.up();
  const spot = await off();
  near(spot, { x: 40, y: 60, width: 120, height: 60 }, "marked");
  await asks.page.evaluate(() => scrollTo(0, 30));
  near(await off(), spot, "scrolled");
  const { width, height } = asks.page.viewportSize()!;
  await asks.page.setViewportSize({ width: width - 20, height: height - 40 });
  near(await off(), spot, "on a smaller screen");
  await asks.page.setViewportSize({ width, height });
  await asks.page.keyboard.press("Escape");
  await asks.point.click();
  await asks.whole.click();
  const all = await off();
  expect(Math.min(all.x, all.y, 240 - all.x - all.width, 1400 - all.y - all.height), "the line around all of it lies on it").toBeGreaterThan(0);
});

for (const [name, ground] of [["the pencil's own pink", PINK], ["a middle tone", ROSE]] as const) {
  test(`the picture the agent gets shows the mark on ${name}`, async ({ asks }) => {
    await asks.open("And this picture?", flat(ground));
    await asks.point.click();
    const area = { x: 40, y: 40, width: 140, height: 80 };
    await asks.drag(area);
    await asks.page.mouse.up();
    await asks.words.fill("Too close.");
    await asks.page.getByRole("button", { name: /^Send/ }).click();
    await expect(asks.said).toHaveText("Sent to the agent. Point at more, or keep looking.");
    // The words go first, so the picture may arrive a moment later.
    let image: Buffer | undefined;
    await expect(() => {
      const file = /(\S+\.png) +the picture, the spot drawn/.exec(asks.agent.notes())?.[1];
      expect(file).toBeDefined();
      image = readFileSync(file!);
    }).toPass();
    expect(await visible(asks.page, image!, area, 1, ground)).toBeGreaterThan(0.9);
    const middle = await pixels(asks.page, image!, { x: 110, y: 80, width: 1, height: 1 });
    expect(contrast(middle[0]![0]!, ground), "what lies inside is left as it was").toBeLessThan(1.05);
  });
}
