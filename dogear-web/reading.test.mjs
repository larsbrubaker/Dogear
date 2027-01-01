import { test } from "node:test";
import assert from "node:assert/strict";
import { cursorAt, secondsAt } from "./src/reading.js";

test("passage location round trips in a partial chapter and after caching", () => {
  const cues = [{index: 7, start: 121, end: 128}, {index: 8, start: 128, end: 142}];
  for (const seconds of [121, 124.5, 128, 132, 141.99]) {
    const cursor = cursorAt(cues, seconds);
    assert.ok(Math.abs(secondsAt(structuredClone(cues), cursor) - seconds) < 1e-9);
  }
  assert.equal(cursorAt(cues, 128), 8);
  assert.equal(cursorAt(cues, 120), undefined);
  assert.equal(secondsAt(cues, 6), undefined);
  assert.equal(secondsAt(undefined, 4), undefined);
});
