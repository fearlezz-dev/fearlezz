import { afterAll, describe, expect, test } from "bun:test";
import { chmodSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { opensPages } from "../../../crates/fearlezz/e2e/network";

const program = fileURLToPath(new URL("../e2e/fixtures/network.ts", import.meta.url));
const node = Bun.which("node")!;
const made: string[] = [];
afterAll(() => made.forEach((dir) => rmSync(dir, { recursive: true })));

/** Runs the program with `tools`, shell scripts by name, found before the machine's own. */
function run(tools: Record<string, string> = {}, env: Record<string, string> = {}) {
  const dir = mkdtempSync(join(tmpdir(), "network-"));
  made.push(dir);
  for (const [name, script] of Object.entries(tools)) {
    writeFileSync(join(dir, name), `#!/bin/sh\n${script}\n`);
    chmodSync(join(dir, name), 0o755);
  }
  const { FEARLEZZ_PAGES_NETWORK: _, ...own } = process.env;
  const ran = Bun.spawnSync([node, program, "a b", "--c"], { env: { ...own, PATH: `${dir}:${own.PATH}`, ...env } });
  const lines = ran.stdout.toString().trim().split("\n");
  return { code: ran.exitCode, pid: ran.pid, said: ran.stderr.toString(), prepared: lines.filter((l) => l === "prepared").length, ...JSON.parse(lines.at(-1)!) };
}

describe.if(process.platform === "linux")("the network the page tests run on", () => {
  // Asked of the machine apart from the code: whether it lets this user make a network and start it.
  const allowed = ["unshare --map-current-user --net --keep-caps ip link set lo up", "setpriv --version"].every(
    (tool) => Bun.spawnSync(["sh", "-c", tool]).exitCode === 0,
  );

  test("is their own where the machine allows it, else the machine's, and it says which", () => {
    const ran = run();
    const own = ran.said.includes("a network of their own");
    expect(own).toBe(allowed);
    expect(ran.said.includes("this machine's network")).toBe(!own);
    if (own) {
      expect(ran.interfaces).toEqual(["lo"]);
      expect(ran.capabilities).toMatch(/^0+$/);
    }
    expect(ran.prepared).toBe(own ? 1 : 0);
    // Still the same program: its arguments, its user, its process and its exit code.
    expect(ran).toMatchObject({ code: 7, args: ["a b", "--c"], uid: process.getuid!(), pid: ran.pid });
  });

  test("is prepared for before it is left, once", () => {
    // Stands in for a machine that allows it: runs what comes after unshare's own flags.
    const ran = run({ unshare: 'while [ "${1#--}" != "$1" ]; do shift; done; exec "$@"', ip: "exit 0", setpriv: 'while [ "${1#--}" != "$1" ]; do shift; done; exec "$@"' });
    expect(ran).toMatchObject({ code: 7, prepared: 1, args: ["a b", "--c"] });
    expect(ran.said.match(/a network of their own/g)).toHaveLength(1);
  });

  test.each([
    ["the machine refuses one", { unshare: "echo 'unshare: write failed /proc/self/uid_map: Operation not permitted' >&2; exit 1" }, "Operation not permitted"],
    ["its loopback cannot start", { unshare: 'while [ "${1#--}" != "$1" ]; do shift; done; exec "$@"', ip: "echo 'RTNETLINK answers: not allowed' >&2; exit 2" }, "RTNETLINK answers: not allowed"],
    ["a tool is missing", { unshare: "echo 'unshare: not found' >&2; exit 127" }, "not found"],
  ])("stays the machine's when %s, with the reason, and everything still runs", (_, tools, why) => {
    const ran = run(tools);
    expect(ran.said).toContain("this machine's network");
    expect(ran.said).toContain(why);
    expect(ran).toMatchObject({ code: 7, prepared: 0, args: ["a b", "--c"] });
  });

  test("is settled once: what the run starts neither asks nor says it again", () => {
    const ran = run({ unshare: "echo asked >&2; exit 1" }, { FEARLEZZ_PAGES_NETWORK: "own" });
    expect(ran).toMatchObject({ code: 7, said: "", prepared: 0 });
  });
});

test.each([
  [["test"], true],
  [["test", "--update-snapshots=all", "review.look.ts"], true],
  // Nothing to protect, or a page of Playwright's own that a browser outside opens.
  [["test", "--list"], false],
  [["test", "--ui"], false],
  [["test", "--ui-port=9000"], false],
  [["show-report"], false],
  [[], false],
])("playwright %p opens pages to protect: %p", (args, opens) => {
  expect(opensPages(args)).toBe(opens);
});
