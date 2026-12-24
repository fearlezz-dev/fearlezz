import { afterAll, expect, mock, test } from "bun:test";
import * as os from "node:os";

const real = { ...os };
afterAll(() => {
  mock.module("node:os", () => real);
});

// The machine keeps its 16 processors whatever share of them this run may use.
test.each([
  [16, 8],
  [5, 2],
  [4, 2],
  [1, 1],
])("with %i of 16 processors to use, the page tests start %i browsers at once", async (allowed, browsers) => {
  mock.module("node:os", () => ({
    ...real,
    cpus: () => Array(16).fill(real.cpus()[0]),
    availableParallelism: () => allowed,
  }));
  const { default: config } = await import(`../playwright.config.ts?allowed=${allowed}`);
  expect(config.workers).toBe(browsers);
});
