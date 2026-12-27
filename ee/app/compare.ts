import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const ee = fileURLToPath(new URL("..", import.meta.url));

/** Where the comparison the page runs in its worker (ee/compare) is once built. */
export const wasmDir = `${ee}target/wasm32-unknown-unknown/release/`;

/** Builds that comparison to wasm, a moment's work when it is built already. */
export function buildCompare(): void {
  execFileSync("cargo", ["build", "--quiet", "--release", "--target", "wasm32-unknown-unknown", "-p", "fearlezz-page-compare"], {
    cwd: ee,
    stdio: "inherit",
  });
}
