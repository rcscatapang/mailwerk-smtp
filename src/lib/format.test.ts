import assert from "node:assert/strict";
import { test } from "node:test";
import { formatFullTime, formatShortTime } from "./format.ts";

test("times follow a change of the time zone while the app runs", () => {
  const received = new Date().toISOString();
  process.env.TZ = "Asia/Manila";
  const before = [formatFullTime(received), formatShortTime(received)];

  process.env.TZ = "America/New_York";
  const after = [formatFullTime(received), formatShortTime(received)];

  assert.notEqual(after[0], before[0]);
  assert.notEqual(after[1], before[1]);
});
