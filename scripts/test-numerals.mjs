// Checks the dot-matrix and LED builders in crates/server/assets/numerals.js.
// Run: node scripts/test-numerals.mjs
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import assert from "node:assert/strict";

const file = new URL("../crates/server/assets/numerals.js", import.meta.url);
const sandbox = { globalThis: {} };
runInNewContext(readFileSync(file, "utf8"), sandbox);
const { dotNumeral, ledDigits, DOT_GLYPHS, LED_SEGMENTS } = sandbox.globalThis.HelvyxNumerals;

// LED: "4:48" gives three digits (4, 4, 8) and one colon, in order.
const led = ledDigits("4:48", { height: 24 });
assert.equal((led.match(/class="led-digit"/g) || []).length, 3);
assert.equal((led.match(/class="led-colon"/g) || []).length, 1);
assert.deepEqual([...led.matchAll(/data-digit="(\d)"/g)].map((m) => m[1]), ["4", "4", "8"]);
assert.match(led, /aria-label="4:48"/);
assert.match(led, /height="24"/);

// LED: the lit segments of each digit match the table, and every digit has seven polygons.
for (const digit of Object.keys(LED_SEGMENTS)) {
  const svg = ledDigits(digit).match(/<svg class="led-digit"[\s\S]*?<\/svg>/)[0];
  const lit = [...svg.matchAll(/class="on" data-seg="(\w)"/g)].map((m) => m[1]).sort().join("");
  assert.equal(lit, [...LED_SEGMENTS[digit]].sort().join(""), `segments of ${digit}`);
  assert.equal((svg.match(/<polygon /g) || []).length, 7, `polygons of ${digit}`);
}

// Dot numeral: 35 cells per character, lit cells match the 5x7 table.
const dots = dotNumeral("48:", { dot: 7 });
assert.equal((dots.match(/<span class="dch">/g) || []).length, 3);
assert.equal((dots.match(/<i/g) || []).length, 3 * 35);
assert.match(dots, /data-dot="7"/);
const ones = dotNumeral("1").match(/<i[^>]*>/g).map((c) => (c.includes("on") ? "1" : "0")).join("");
assert.equal(ones, DOT_GLYPHS["1"].join(""));

// Unknown characters render as blank cells, never as text.
assert.equal((dotNumeral("x").match(/class="on"/g) || []).length, 0);
assert.equal(ledDigits("x").includes("<svg"), false);

console.log("numerals ok");
