// Helvyx numerals: dot-matrix digits and LED seven-segment countdowns.
// Pure markup builders, no user text: only digits, ':' and spaces are read.
// Tables come from the design spec §5; colours and sizes live in dashboard.css.
(function (global) {
  "use strict";

  // 5x7 dot matrix, one string per row (1 = lit).
  const DOT_GLYPHS = {
    "0": ["01110", "10001", "10011", "10101", "11001", "10001", "01110"],
    "1": ["00100", "01100", "00100", "00100", "00100", "00100", "01110"],
    "2": ["01110", "10001", "00001", "00010", "00100", "01000", "11111"],
    "3": ["11111", "00010", "00100", "00010", "00001", "10001", "01110"],
    "4": ["00010", "00110", "01010", "10010", "11111", "00010", "00010"],
    "5": ["11111", "10000", "11110", "00001", "00001", "10001", "01110"],
    "6": ["00110", "01000", "10000", "11110", "10001", "10001", "01110"],
    "7": ["11111", "00001", "00010", "00100", "01000", "01000", "01000"],
    "8": ["01110", "10001", "10001", "01110", "10001", "10001", "01110"],
    "9": ["01110", "10001", "10001", "01111", "00001", "00010", "01100"],
    ":": ["00000", "00100", "00100", "00000", "00100", "00100", "00000"],
    " ": ["00000", "00000", "00000", "00000", "00000", "00000", "00000"],
  };

  // Seven segments a (top) to g (middle), lit per digit.
  const LED_SEGMENTS = {
    "0": "abcdef", "1": "bc", "2": "abged", "3": "abgcd", "4": "fgbc",
    "5": "afgcd", "6": "afgedc", "7": "abc", "8": "abcdefg", "9": "abcdfg",
  };

  // Polygons in a 40x64 box. Horizontal bars run x 9..31 at y 6, 32, 58;
  // vertical bars run at x 6 and 34. Each bar is 6 units thick.
  function hBar(xa, xb, y) {
    return `${xa},${y} ${xa + 3},${y - 3} ${xb - 3},${y - 3} ${xb},${y} ${xb - 3},${y + 3} ${xa + 3},${y + 3}`;
  }
  function vBar(x, ya, yb) {
    return `${x},${ya} ${x + 3},${ya + 3} ${x + 3},${yb - 3} ${x},${yb} ${x - 3},${yb - 3} ${x - 3},${ya + 3}`;
  }
  const SEGMENT_POINTS = {
    a: hBar(9, 31, 6),
    b: vBar(34, 9, 29),
    c: vBar(34, 35, 55),
    d: hBar(9, 31, 58),
    e: vBar(6, 35, 55),
    f: vBar(6, 9, 29),
    g: hBar(9, 31, 32),
  };

  // Dot-matrix numeral: one <span class="dch"> per character, 35 cells each.
  // Lit cells carry class "on"; `dot` (px) is written to data-dot for CSS.
  function dotNumeral(text, { dot } = {}) {
    const chars = [...String(text)].map((c) => (DOT_GLYPHS[c] ? c : " "));
    const glyphs = chars.map((c) => {
      const cells = DOT_GLYPHS[c].flatMap((row) => [...row]).map((bit) => `<i${bit === "1" ? ' class="on"' : ""}></i>`);
      return `<span class="dch">${cells.join("")}</span>`;
    });
    const size = dot ? ` data-dot="${Number(dot)}"` : "";
    return `<span class="dnum" aria-hidden="true"${size}>${glyphs.join("")}</span>`;
  }

  // LED countdown: one 40x64 SVG per digit, colon as two rects.
  // Lit segments are class "on", unlit are "off". `height` (px) sets the SVG height.
  function ledDigits(text, { height = 32 } = {}) {
    const h = Number(height);
    const parts = [];
    for (const c of String(text)) {
      if (c === ":") {
        parts.push('<svg class="led-colon" viewBox="0 0 40 64" aria-hidden="true" height="' + h + '">'
          + '<rect class="on" x="15" y="18" width="10" height="10"></rect>'
          + '<rect class="on" x="15" y="38" width="10" height="10"></rect></svg>');
      } else if (LED_SEGMENTS[c]) {
        const lit = LED_SEGMENTS[c];
        const polys = Object.keys(SEGMENT_POINTS).map((seg) => {
          const cls = lit.includes(seg) ? "on" : "off";
          return `<polygon class="${cls}" data-seg="${seg}" points="${SEGMENT_POINTS[seg]}"></polygon>`;
        });
        parts.push(`<svg class="led-digit" viewBox="0 0 40 64" aria-hidden="true" height="${h}" data-digit="${c}">${polys.join("")}</svg>`);
      }
    }
    return `<span class="led" role="img" aria-label="${String(text).replace(/[^0-9:]/g, "")}">${parts.join("")}</span>`;
  }

  global.HelvyxNumerals = { dotNumeral, ledDigits, DOT_GLYPHS, LED_SEGMENTS };
})(typeof window !== "undefined" ? window : globalThis);
