// What network.test.ts starts in place of Playwright: says where it runs, once on its network.
import { readFileSync } from "node:fs";

// Node itself runs this file, and it finds a module only by its whole name.
const { ownNetwork } = (await import(new URL("../../../../crates/fearlezz/e2e/network.ts", import.meta.url).href)) as typeof import("../../../../crates/fearlezz/e2e/network");

ownNetwork(() => console.log("prepared"));
const interfaces = readFileSync("/proc/net/dev", "utf8").split("\n").slice(2).filter(Boolean).map((line) => line.split(":")[0]!.trim());
const capabilities = /^CapEff:\s*(\w+)/m.exec(readFileSync("/proc/self/status", "utf8"))![1];
console.log(JSON.stringify({ interfaces, capabilities, uid: process.getuid!(), pid: process.pid, args: process.argv.slice(2) }));
process.exit(7);
