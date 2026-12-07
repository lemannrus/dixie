import test from "node:test";
import assert from "node:assert/strict";
import {
  DEDUP_WINDOW_MS,
  createTranscriptState,
  endTranscriptTurn,
  joinFragment,
  pushTranscript,
} from "../src/store.ts";

test("joinFragment inserts space between word/punctuation and letter", () => {
  assert.equal(joinFragment("я", "това"), "я това");
  assert.equal(joinFragment("я", "готова"), "я готова");
  assert.equal(joinFragment("Hello,", "there"), "Hello, there");
  assert.equal(joinFragment("100", "рублей"), "100 рублей");
  // Known trade-off of the heuristic when a word is split mid-word:
  assert.equal(joinFragment("три", "дцать"), "три дцать");
});

test("joinFragment does not insert space before punctuation or when whitespace exists", () => {
  assert.equal(joinFragment("Hello", ", there"), "Hello, there");
  assert.equal(joinFragment("Hello", "!"), "Hello!");
  assert.equal(joinFragment("Hello ", "there"), "Hello there");
  assert.equal(joinFragment("Hello", " there"), "Hello there");
  assert.equal(joinFragment("«", "Дикси"), "«Дикси");
  assert.equal(joinFragment("", "Hello"), "Hello");
  assert.equal(joinFragment("Hello", ""), "Hello");
});

test("pushTranscript joins fragments within an open turn", () => {
  let s = createTranscriptState();
  s = pushTranscript(s, "dixie", "Звучит отлично, я", 1000);
  s = pushTranscript(s, "dixie", "готова", 1100);
  s = pushTranscript(s, "dixie", "!", 1200);
  assert.deepEqual(s.lines, [{ role: "dixie", text: "Звучит отлично, я готова!" }]);
});

test("duplicate line within DEDUP_WINDOW_MS is suppressed (single chunk)", () => {
  let s = createTranscriptState();
  s = pushTranscript(s, "dixie", "Привет!", 1000);
  s = endTranscriptTurn(s, 1500);
  s = pushTranscript(s, "dixie", "Привет!", 1500 + DEDUP_WINDOW_MS - 100);
  s = endTranscriptTurn(s, 1500 + DEDUP_WINDOW_MS);
  assert.deepEqual(s.lines, [{ role: "dixie", text: "Привет!" }]);
});

test("duplicate line within DEDUP_WINDOW_MS is suppressed (streamed)", () => {
  let s = createTranscriptState();
  s = pushTranscript(s, "dixie", "Привет!", 1000);
  s = endTranscriptTurn(s, 1500);
  s = pushTranscript(s, "dixie", "Привет", 2000);
  s = pushTranscript(s, "dixie", "!", 2100);
  s = endTranscriptTurn(s, 2200);
  assert.deepEqual(s.lines, [{ role: "dixie", text: "Привет!" }]);
});

test("identical line after DEDUP_WINDOW_MS or from different role is kept", () => {
  let s = createTranscriptState();
  s = pushTranscript(s, "dixie", "Привет!", 1000);
  s = endTranscriptTurn(s, 1500);
  // Different role immediately after -> kept
  s = pushTranscript(s, "user", "Привет!", 1600);
  s = endTranscriptTurn(s, 1700);
  // Same role after window -> kept
  s = pushTranscript(s, "user", "Привет!", 1700 + DEDUP_WINDOW_MS + 100);
  s = endTranscriptTurn(s, 1700 + DEDUP_WINDOW_MS + 200);
  assert.equal(s.lines.length, 3);
});
