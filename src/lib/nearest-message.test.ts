import assert from "node:assert/strict";
import { test } from "node:test";
import { nearestMessage } from "./nearest-message.ts";

test("opens the message below the removed one, or else the one above", () => {
  const cases = [
    { before: [5, 4, 3], removed: 4, left: [5, 3], opens: 3 },
    { before: [5, 4, 3], removed: 3, left: [5, 4], opens: 4 },
    { before: [5, 4, 3, 2], removed: 4, left: [5, 2], opens: 2 },
    { before: [5, 4], removed: 4, left: [6, 5], opens: 5 },
    { before: [5], removed: 5, left: [], opens: null },
  ];
  for (const { before, removed, left, opens } of cases) {
    assert.equal(nearestMessage(before, removed, new Set(left)), opens);
  }
});
