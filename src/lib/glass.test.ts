import assert from "node:assert/strict";
import { test } from "node:test";
import { hasGlass } from "./glass.ts";

const windows = (platformVersion: string) => ({
  getHighEntropyValues: () => Promise.resolve({ platformVersion }),
});

test("macOS and Windows 11 have glass, and Windows 10 does not", async () => {
  assert.equal(await hasGlass(undefined), true);
  assert.equal(await hasGlass(windows("13.0.0")), true);
  assert.equal(await hasGlass(windows("19.0.0")), true);
  assert.equal(await hasGlass(windows("10.0.0")), false);
});
