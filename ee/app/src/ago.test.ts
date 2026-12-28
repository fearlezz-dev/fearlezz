import { expect, test } from "bun:test";
import { ago } from "./ago";

const DAY = 86400;

test("one day is a day, more are days", () => {
  expect([DAY - 1, DAY, 2 * DAY - 1, 2 * DAY, 40 * DAY].map(ago)).toEqual(["23 h ago", "1 day ago", "1 day ago", "2 days ago", "40 days ago"]);
});

test("under a day it is said in hours, minutes or as just now", () => {
  expect([0, 59, 60, 3599, 3600].map(ago)).toEqual(["just now", "just now", "1 min ago", "59 min ago", "1 h ago"]);
});
