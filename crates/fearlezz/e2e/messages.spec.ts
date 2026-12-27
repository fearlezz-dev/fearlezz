// What the bar says of a note and of the agent: never something of another note, and what is said
// during a silence stays when the gate answers again. That the silence itself is said and taken back
// is in asks.spec.ts.
import type { Route } from "@playwright/test";
import { type Asks, expect, test } from "./gate";
import { png } from "./picture";

const PICTURE = png(240, 180, () => [119, 119, 119]);
const SENT = "Sent to the agent. Point at more, or keep looking.";
const SILENT = "The agent's machine does not answer. The question may be over.";

/**
 * Holds each time the page asks which question is open until the test lets it go or fails it.
 * The page asks again only after it dealt with the answer, so the next one says it did.
 */
async function held(asks: Asks): Promise<() => Promise<Route>> {
  const waiting: Route[] = [];
  await asks.page.route("**/__fearlezz/question", (route) => void waiting.push(route));
  return async () => {
    await expect.poll(() => waiting.length).toBeGreaterThan(0);
    return waiting.shift()!;
  };
}

async function send(asks: Asks, words: string): Promise<void> {
  await asks.point.click();
  await asks.whole.click();
  await asks.words.fill(words);
  await asks.note.getByRole("button", { name: /^Send/ }).click();
}

/** Sends a note that never reaches the gate, and gives it up. */
async function failAndCancel(asks: Asks): Promise<void> {
  await asks.page.route("**/__fearlezz/notes", (route) => route.abort());
  await send(asks, "This one never arrives.");
  await expect(asks.note.getByRole("alert")).toHaveText(/^Not sent/);
  await asks.note.getByRole("button", { name: /^Cancel/ }).click();
  await expect(asks.note).toBeHidden();
}

test("a note that failed and was cancelled never reads as sent", async ({ asks }) => {
  await asks.open("Is this right?", PICTURE);
  await send(asks, "The first one.");
  await expect(asks.said).toHaveText(SENT);
  await failAndCancel(asks);
  await expect(asks.said).toHaveText("");
});

test("a picture that fails late says nothing once a later note failed", async ({ asks }) => {
  const pictures: Route[] = [];
  await asks.page.route("**/__fearlezz/notes/*/picture", (route) => void pictures.push(route));
  await asks.open("Is this right?", PICTURE);
  await send(asks, "The first one.");
  await expect(asks.said).toHaveText(SENT);
  await expect.poll(() => pictures.length).toBe(1);
  await failAndCancel(asks);
  const failed = asks.page.waitForEvent("requestfailed", (request) => request.url().endsWith("/picture"));
  await pictures[0]!.abort();
  await failed;
  await asks.drawn();
  await expect(asks.said).toHaveText("");
});

test("a note that failed after a yes leaves the yes said", async ({ asks }) => {
  await asks.open("Is this right?", PICTURE);
  const next = await held(asks);
  const before = await next();
  await asks.page.getByRole("button", { name: "Yes, go on" }).click();
  const after = await next(); // Asked once the yes is there, while the person begins to point.
  await asks.point.click();
  await asks.whole.click();
  await asks.words.fill("This one never arrives.");
  await after.continue();
  await expect(asks.page.locator("#yes")).toBeDisabled();
  await before.abort();
  await asks.page.route("**/__fearlezz/notes", (route) => route.abort());
  await asks.note.getByRole("button", { name: /^Send/ }).click();
  await expect(asks.note.getByRole("alert")).toHaveText(/^Not sent/);
  await asks.note.getByRole("button", { name: /^Cancel/ }).click();
  await expect(asks.said).toHaveText("You said yes. The agent goes on.");
});

test("a note sent just before the gate answers again still reads as sent", async ({ asks }) => {
  await asks.open("Is this right?", PICTURE);
  const next = await held(asks);
  await (await next()).abort();
  await expect(asks.said).toHaveText(SILENT);
  const answer = await next();
  await send(asks, "The first one.");
  await expect(asks.said).toHaveText(SENT);
  await answer.continue();
  await next();
  await expect(asks.said).toHaveText(SENT);
});

test("a question that comes as the gate answers again says the agent asked again", async ({ asks }) => {
  await asks.open("Is this right?", PICTURE);
  const next = await held(asks);
  await (await next()).abort();
  await expect(asks.said).toHaveText(SILENT);
  const answer = await next();
  asks.agent.ask("And now?", PICTURE);
  await answer.continue();
  await next();
  await expect(asks.band).toContainText("And now?");
  await expect(asks.said).toHaveText("The agent asked again.");
});

test("a note that failed in a silence leaves the silence said", async ({ asks }) => {
  await asks.open("Is this right?", PICTURE);
  const next = await held(asks);
  await (await next()).abort();
  await expect(asks.said).toHaveText(SILENT);
  await next(); // Never answered, so nothing says it anew.
  await failAndCancel(asks);
  await expect(asks.said).toHaveText(SILENT);
});

test("a note cancelled before it was sent leaves what was said of the last one", async ({ asks }) => {
  await asks.open("Is this right?", PICTURE);
  await send(asks, "The first one.");
  await expect(asks.said).toHaveText(SENT);
  await asks.point.click();
  await asks.page.getByRole("button", { name: /^Cancel/ }).click();
  await expect(asks.said).toHaveText(SENT);
});
