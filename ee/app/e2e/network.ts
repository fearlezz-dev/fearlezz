// The page tests on a network of their own. Chromium gives up everything it is loading when the
// machine's network changes (ERR_NETWORK_CHANGED), also what comes over loopback, and a container
// that starts or stops anywhere on the machine changes it: the page then stays blank until its
// test runs out of time. On Linux a program may have a network with nothing but loopback, which
// nothing else changes, so the tests, the page's server and the browsers go there together.
import { spawnSync } from "node:child_process";

/** Which network this run is on, for what it starts itself: Playwright's workers read the config too. */
const SETTLED = "FEARLEZZ_PAGES_NETWORK";

/** Makes the network, as the same user. `ip` needs the capabilities in it, and what runs there
 * after gets none, also when that user is root. */
const ENTER = ["--map-current-user", "--net", "--keep-caps", "sh", "-c", 'ip link set lo up && exec setpriv --ambient-caps=-all --inh-caps=-all --bounding-set=-all "$@"', "sh"];

/** Whether `playwright` with these arguments opens the pages itself. A list opens none, and its UI
 * mode is a page of its own that a browser outside may open. */
export const opensPages = (args: readonly string[]): boolean =>
  args[0] === "test" && !args.some((arg) => arg === "--list" || arg.startsWith("--ui"));

/** Runs this program on a network of its own from here on: it starts anew in place, with its
 * arguments, process and exit code. `prepare` runs before, for what needs the internet. A machine that
 * allows no such network runs it on its own, and it says so with the reason. */
export function ownNetwork(prepare: () => void): void {
  if (process.platform !== "linux" || process.env[SETTLED]) return;
  const tried = spawnSync("unshare", [...ENTER, "true"], { encoding: "utf8" });
  if (tried.status !== 0 || !process.execve) {
    const why = tried.error?.message ?? (tried.stderr.trim() || (process.execve ? `unshare ended with ${tried.status ?? tried.signal}` : "this Node cannot start anew in place"));
    console.error(`The page tests run on this machine's network, whose changes can blank a page: ${why}`);
    process.env[SETTLED] = "shared";
    return;
  }
  prepare();
  console.error("The page tests run on a network of their own.");
  const program = [process.execPath, ...process.execArgv, ...process.argv.slice(1)];
  process.execve("/bin/sh", ["sh", "-c", 'exec unshare "$@"', "sh", ...ENTER, ...program], { ...process.env, [SETTLED]: "own" });
}
