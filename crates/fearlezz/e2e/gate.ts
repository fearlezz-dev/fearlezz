// The gate as an agent and a person meet it: a repository of its own with a question in its
// journal, the real binary, and a made up app to ask about.
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { test as base, expect, type Locator, type Page } from "@playwright/test";
import type { Box } from "./picture";

const FEARLEZZ = fileURLToPath(new URL("../../../target/debug/fearlezz", import.meta.url));

// Parts that a drawing of the page, or a bar over it, could disturb: one that stays in place, one
// that sticks, fields, and more than fits a screen.
const APP = `<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width"><title>Orders</title><link rel="icon" href="data:,">
<style>
  body { margin: 0; font: 16px/1.5 sans-serif; background: #fff; color: #222; }
  header { position: fixed; inset: 0 0 auto; padding: 8px; background: #2b6; }
  main { padding: 56px 8px 8px; } h2 { position: sticky; top: 40px; margin: 0; background: #fd8; }
  footer { position: fixed; inset: auto 0 0; padding: 8px; background: #68c; }
</style>
<header>Orders</header><main><label>Name <input value="First order"></label><h2>Rows</h2>
${Array.from({ length: 60 }, (_, i) => `<p>Row ${i + 1}</p>`).join("")}</main><footer>Total: 60</footer></html>`;

/** Asks as the agent does. */
export class Agent {
  readonly #folder = mkdtempSync(join(tmpdir(), "fearlezz-asks-"));
  readonly #repo = join(this.#folder, "repo");
  readonly #env: NodeJS.ProcessEnv;
  #pictures = 0;

  constructor() {
    // Nothing of the developer's own, and nothing of a Fearlezz or a workflow that runs this.
    const kept = Object.entries(process.env).filter(([name]) => name !== "CI" && !/^(FEARLEZZ|GITHUB|GIT|ACTIONS|RUNNER)_/.test(name));
    this.#env = {
      ...Object.fromEntries(kept),
      XDG_CONFIG_HOME: join(this.#folder, "config"),
      XDG_CACHE_HOME: join(this.#folder, "cache"),
      FEARLEZZ_NO_UPDATE_CHECK: "1",
      GIT_CONFIG_GLOBAL: "/dev/null",
      GIT_CONFIG_NOSYSTEM: "1",
    };
  }

  /** Makes the repository, with a branch at work. */
  begin(): void {
    mkdirSync(this.#repo);
    writeFileSync(join(this.#repo, "fearlezz.toml"), '[check.tests]\nrun = "true"\nstage = "working"\n\n[host]\noff = true\n');
    this.#run("git", "init", "--quiet", "--initial-branch=main");
    this.#run("git", "add", ".");
    this.#run("git", "-c", "user.name=test", "-c", "user.email=test@example.com", "commit", "--quiet", "--message=start");
    this.#run("git", "switch", "--quiet", "--create=feat/x");
  }

  #run(program: string, ...args: string[]): string {
    return execFileSync(program, args, { cwd: this.#repo, env: this.#env, encoding: "utf8" });
  }

  /** Asks `question` about the picture, or the app at the address, `show`. Gives the link to open. */
  ask(question: string, show: Buffer | string): string {
    let shown = show;
    if (typeof shown !== "string") {
      const file = join(this.#folder, `picture-${++this.#pictures}.png`);
      writeFileSync(file, shown);
      shown = file;
    }
    const said = this.#run(FEARLEZZ, "say", "ask", question, "--show", shown);
    const link = /link: (\S+)/.exec(said)?.[1];
    if (!link) throw new Error(`no link in ${said}`);
    return link;
  }

  /** What `fearlezz --notes` says of what the person sent. */
  notes(): string {
    return this.#run(FEARLEZZ, "--notes");
  }

  /** Takes the repository away, which ends its gate. */
  end(): void {
    rmSync(this.#folder, { recursive: true, force: true, maxRetries: 5 });
  }
}

/** The page of the gate as a person has it open. */
export class Asks {
  constructor(
    readonly page: Page,
    readonly agent: Agent,
  ) {}

  get band(): Locator {
    return this.page.locator("#band");
  }
  /** What the agent asks about: the app in its frame, or the picture. */
  get shown(): Locator {
    return this.page.getByTitle("What the agent asks about").or(this.page.getByAltText("What the agent asks about"));
  }
  get point(): Locator {
    return this.page.getByRole("button", { name: "Point at something" });
  }
  get whole(): Locator {
    return this.page.getByRole("button", { name: /^The whole (screen|picture)$/ });
  }
  get words(): Locator {
    return this.page.getByRole("textbox", { name: "What is wrong here?" });
  }
  get mark(): Locator {
    return this.page.locator("#mark");
  }
  get note(): Locator {
    return this.page.getByRole("form", { name: "Your note" });
  }
  get said(): Locator {
    return this.page.locator("#said");
  }

  /** Asks, and opens the link as the person does. */
  async open(question: string, show: Buffer | string): Promise<void> {
    await this.page.goto(this.agent.ask(question, show));
    await this.page.getByRole("button", { name: "Open" }).click();
    await expect(this.shown).toBeVisible();
    await expect(this.point).toBeEnabled();
    if (typeof show === "string") await expect(this.shown.contentFrame().getByText("Total: 60")).toBeVisible();
    await this.page.evaluate(() => document.fonts.ready);
    await this.drawn();
  }

  /** Waits until what changed so far is on the screen, with what the page measures of it. */
  async drawn(): Promise<void> {
    await this.page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  }

  async at(part: Locator): Promise<Box> {
    const box = await part.boundingBox();
    if (!box) throw new Error("it is not on the screen");
    return box;
  }

  /** Begins to drag around `area`, from the corner of what is shown, and holds it there. */
  async drag(area: Box): Promise<void> {
    const on = await this.at(this.shown);
    const { mouse } = this.page;
    await mouse.move(on.x + area.x, on.y + area.y);
    await mouse.down();
    await mouse.move(on.x + area.x + area.width, on.y + area.y + area.height, { steps: 4 });
    await this.drawn();
  }

  /** From now on the gate does not answer which question is open; what ends that is returned. */
  async silence(): Promise<() => Promise<void>> {
    const question = "**/__fearlezz/question";
    await this.page.route(question, (route) => route.abort());
    return () => this.page.unroute(question);
  }
}

export const test = base.extend<{ app: string; asks: Asks }>({
  app: async ({}, use) => {
    const server = createServer((_, reply) => reply.setHeader("content-type", "text/html").end(APP));
    await new Promise<void>((up) => server.listen(0, "127.0.0.1", up));
    await use(`http://127.0.0.1:${(server.address() as AddressInfo).port}/`);
    server.closeAllConnections();
    server.close();
  },
  asks: async ({ page }, use) => {
    const wrong: Error[] = [];
    page.on("pageerror", (error) => wrong.push(error));
    const agent = new Agent();
    try {
      agent.begin();
      await use(new Asks(page, agent));
    } finally {
      agent.end();
    }
    expect(wrong, "the page's script ran without an error").toEqual([]);
  },
});
export { expect };
