// Drawings of every part, in the part's own coordinates (10 units = 0.1 inch),
// at their real size. The style is flat: a few plain tones for each part, and
// thick grey legs that end in the holes. The larger shaded surfaces use the
// gradients in defs.ts. The workspace adds invisible hit circles on the pins.
import type { PartDef, PinDef, Point, Screen } from "../api";
import { lcdGlyph } from "./lcdfont";
import { SHAFT, armTurn } from "./servoarm";

const esc = (s: string): string => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const FONT = `font-family="Segoe UI, Arial, sans-serif"`;

// ---------- Small building blocks ----------

/** The grey of metal legs, and of the light that falls on them. */
const METAL = "#8c8c8c";
const METAL_LIGHT = "#adadad";

/** A straight metal leg from (x, y1) down to (x, y2). */
const leg = (x: number, y1: number, y2: number, w = 3): string =>
  `<rect x="${x - w / 2}" y="${y1}" width="${w}" height="${y2 - y1}" fill="${METAL}"/><rect x="${x - w / 2}" y="${y1}" width="${w * 0.3}" height="${y2 - y1}" fill="${METAL_LIGHT}"/>`;

/** A leg along a path, for legs that are bent. */
const bentLeg = (d: string, w = 3): string =>
  `<path d="${d}" fill="none" stroke="${METAL}" stroke-width="${w}" stroke-linejoin="round"/><path d="${d}" fill="none" stroke="${METAL_LIGHT}" stroke-width="${w * 0.3}" stroke-linejoin="round" transform="translate(${-w * 0.35} 0)"/>`;

/** One square socket of a black female header. */
const socket = (x: number, y: number): string =>
  `<rect x="${x - 4.6}" y="${y - 4.6}" width="9.2" height="9.2" fill="url(#g-black)"/><rect x="${x - 2.2}" y="${y - 2.2}" width="4.4" height="4.4" fill="#0b0b0b"/><rect x="${x - 2.2}" y="${y + 1.2}" width="4.4" height="1" fill="#3a3a3a"/>`;

/** A gold-plated through-hole pad, as on the edge of a module. */
const pad = (p: PinDef): string =>
  `<circle cx="${p.x}" cy="${p.y}" r="3.4" fill="url(#g-gold)"/><circle cx="${p.x}" cy="${p.y}" r="1.5" fill="#2b2418"/>`;

/** A male header pin seen from above: black collar with a gold square. */
const malePin = (p: PinDef): string =>
  `<rect x="${p.x - 4.5}" y="${p.y - 4.5}" width="9" height="9" fill="url(#g-black)"/><rect x="${p.x - 1.7}" y="${p.y - 1.7}" width="3.4" height="3.4" fill="url(#g-gold)"/>`;

const text = (x: number, y: number, s: string, size: number, fill: string, extra = ""): string =>
  `<text x="${x}" y="${y}" font-size="${size}" fill="${fill}" ${FONT} ${extra}>${esc(s)}</text>`;

/** Label written upwards (rotated -90) with its end or start at (x, y). */
const vlabel = (x: number, y: number, s: string, size: number, fill: string, anchor: "start" | "middle" | "end"): string =>
  `<text x="${x}" y="${y}" transform="rotate(-90 ${x} ${y})" font-size="${size}" fill="${fill}" text-anchor="${anchor}" dominant-baseline="middle" ${FONT}>${esc(s)}</text>`;

const smd = (x: number, y: number, w: number, h: number, color = "#9a7b4f"): string =>
  `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="0.4" fill="${color}"/><rect x="${x}" y="${y}" width="${w * 0.22}" height="${h}" fill="#d8dadc"/><rect x="${x + w * 0.78}" y="${y}" width="${w * 0.22}" height="${h}" fill="#d8dadc"/>`;

// ---------- Resistor ----------

const RESISTOR_COLORS = ["#1a1a1a", "#7b4a1e", "#d42a2a", "#f07b16", "#f5d320", "#2e9e48", "#1e5bc6", "#7d3fb0", "#8c8c8c", "#f4f4f4"];

/** Colour bands for a resistor value in ohms. */
function bands(ohms: number): string[] {
  if (!Number.isFinite(ohms) || ohms < 10) return ["#1a1a1a", "#1a1a1a", "#1a1a1a"];
  const digits = Math.round(ohms).toString();
  const a = Number(digits[0] ?? "0");
  const b = Number(digits[1] ?? "0");
  const mult = digits.length - 2;
  return [RESISTOR_COLORS[a] ?? "#000", RESISTOR_COLORS[b] ?? "#000", RESISTOR_COLORS[mult] ?? "#000"];
}

export const LED_COLORS: Record<string, string> = {
  red: "#e8262b",
  green: "#22b14c",
  blue: "#1f6fe0",
  yellow: "#ffd21f",
  amber: "#ff9a0d",
  white: "#f4f7fb",
};

export const RESISTOR_VALUES = ["100", "220", "330", "1000", "4700", "10000", "100000"];

export function ohmsText(v: string): string {
  const n = Number(v);
  if (n >= 1000000) return `${n / 1000000} MΩ`;
  if (n >= 1000) return `${n / 1000} kΩ`;
  return `${n} Ω`;
}

function resistor(props: Record<string, string>): string {
  const [b1, b2, b3] = bands(Number(props.ohms ?? "220"));
  // Thicker at both ends, where the first and the last band are.
  const body =
    "M7 5C7 1.4 8.6 0 11 0h2.6c1.7 0 2 1.1 3.7 1.1h5.4c1.7 0 2-1.1 3.7-1.1H29c2.4 0 4 1.4 4 5s-1.6 5-4 5h-2.6c-1.7 0-2-1.1-3.7-1.1h-5.4c-1.7 0-2 1.1-3.7 1.1H11C8.6 10 7 8.6 7 5z";
  const band = (x: number, c: string): string => `<rect x="${x}" y="0" width="2.7" height="10" fill="${c}"/>`;
  return `<clipPath id="clip-res"><path d="${body}"/></clipPath>
    <path d="${body}" fill="#dfc08a"/>
    <g clip-path="url(#clip-res)">${band(10.2, b1 ?? "#000")}${band(16.2, b2 ?? "#000")}${band(20.5, b3 ?? "#000")}${band(27.2, "#b8901f")}
      <rect x="7" y="1.7" width="26" height="1.7" fill="#fff" opacity="0.38"/><rect x="7" y="7.8" width="26" height="2.2" fill="#000" opacity="0.14"/></g>`;
}

// ---------- LED ----------

/** The dome of a 5 mm LED and the rim below it, centred on x = cx. The rim is
 *  flat on the right, where the short leg (−) is, as on real LEDs. */
const dome = (cx: number): string => `M${cx - 8.2} 26V8.2a8.2 8.2 0 0 1 16.4 0V26z`;
const rim = (cx: number): string => `M${cx - 10.4} 26.2q0-1.2 1.2-1.2h18.4v5.4q-9.4 3.4-19.6 0z`;
const LED_DOME = dome(10);

/** The glass body of an LED in one colour. */
function ledBody(cx: number, c: string, glass: number): string {
  // A light layer under the coloured dome hides the breadboard behind it; the
  // colour on top lets a little through, so the LED looks like glass.
  return `<path d="${dome(cx)}" fill="#f6f3f0"/><path d="${dome(cx)}" fill="${c}" fill-opacity="${glass}"/>
    <path d="M${cx + 1.4} 26V15.4l4.8-2.3V26z" fill="#000" opacity="0.2"/><path d="M${cx - 4.6} 26V16h2.8v10z" fill="#000" opacity="0.2"/>
    <path d="M${cx - 3.2} 16l5-1.4" stroke="#000" stroke-opacity="0.25" stroke-width="0.6"/>
    <path d="M${cx + 8.2} 26V8.2a8.2 8.2 0 0 0-3.4-6.6c1 2 1.5 4 1.5 6.6V26z" fill="#000" opacity="0.13"/>
    <path d="M${cx - 5.5} 21V9.6a6 6 0 0 1 2.6-4.9" stroke="#fff" stroke-opacity="0.7" stroke-width="1.8" fill="none" stroke-linecap="round"/>
    <path d="${rim(cx)}" fill="${c}"/><path d="M${cx - 10.4} 28v2.4q10.2 3.4 19.6 0V28q-9.4 3-19.6 0z" fill="#000" opacity="0.2"/>
    <path d="M${cx - 9.6} 25.9h18.8" stroke="#fff" stroke-opacity="0.45" stroke-width="0.9"/>`;
}

/** An LED stands on its legs, a little above the box of its part and nearer to
 *  the straight leg. */
const raised = (drawing: string): string => `<g transform="translate(1.4 -10)">${drawing}</g>`;

function led(props: Record<string, string>): string {
  return raised(ledBody(10, LED_COLORS[props.color ?? "red"] ?? "#e8262b", 0.82));
}

/** Common cathode RGB LED: four legs R, K (longest), G, B fanning out from one dome. */
function rgbLed(): string {
  const fan = (from: number, to: number): string => bentLeg(`M${from} 28V31L${to} 35.5V40`);
  const tag = (x: number, c: string): string => `<rect x="${x - 2.1}" y="36" width="4.2" height="2" rx="0.6" fill="${c}"/>`;
  return `${fan(13.4, 5)}${fan(17.8, 15)}${fan(22.2, 25)}${fan(26.6, 35)}
    ${tag(5, "#e8262b")}${tag(15, "#3a3a3a")}${tag(25, "#22b14c")}${tag(35, "#1f6fe0")}
    ${ledBody(20, "#e3e7ec", 0.75)}
    <rect x="15.4" y="17" width="2.8" height="3.6" fill="#e8262b" opacity="0.6"/><rect x="18.6" y="17" width="2.8" height="3.6" fill="#22b14c" opacity="0.6"/><rect x="21.8" y="17" width="2.8" height="3.6" fill="#1f6fe0" opacity="0.6"/>`;
}

/** Two-leg colour-changing RGB LED: looks like a plain milky LED. */
function rgbLed2(): string {
  return raised(`${ledBody(10, "#e3e7ec", 0.75)}<rect x="6.4" y="16.6" width="7.2" height="3.8" rx="0.6" fill="url(#g-rainbow)" opacity="0.75"/>`);
}

// ---------- Small parts ----------

function diode(): string {
  return `<rect x="9" y="0.8" width="22" height="8.4" rx="1.4" fill="#1f2022"/><rect x="25" y="0.8" width="3.2" height="8.4" fill="#c9cccf"/>
    <rect x="9" y="2" width="22" height="1.5" fill="#fff" opacity="0.2"/><path d="M9 7.2h22v.6q0 1.4-1.4 1.4H10.4Q9 9.2 9 7.8z" fill="#000" opacity="0.3"/>`;
}

function ldr(): string {
  // The light-sensitive track winds over the disc.
  return `<circle cx="10" cy="10" r="9.6" fill="#a5722f"/><circle cx="10" cy="10" r="8.5" fill="#edc88b"/>
    <path d="M4.8 5.2h9.8v2.4H5.4V10h9.2v2.4H5.4v2.4h9.8" fill="none" stroke="#b3331d" stroke-width="1.3"/>
    <path d="M4.2 6.6a6.8 6.8 0 0 1 3-3.4" stroke="#fff" stroke-opacity="0.7" stroke-width="1.1" fill="none" stroke-linecap="round"/>`;
}

function capacitor(): string {
  // A can standing upright. The pale stripe marks the − leg.
  return `<path d="M1-10v31q9 4.6 18 0v-31z" fill="#27357a"/><path d="M13.4-10v32.6q3-.4 5.6-1.6v-31z" fill="#c8cfe6"/>
    ${[-3, 5, 13].map((y) => `<rect x="14.9" y="${y}" width="2.8" height="1.3" fill="#27357a"/>`).join("")}
    <path d="M3-8.6v29.4q1 .5 2 .8V-8z" fill="#fff" opacity="0.28"/><path d="M1 17.6v3.4q9 4.6 18 0v-3.4q-9 4.4-18 0z" fill="#000" opacity="0.25"/>
    <ellipse cx="10" cy="-10" rx="9" ry="3.6" fill="#27357a"/><ellipse cx="10" cy="-10" rx="7.4" ry="2.8" fill="#b9bdc2"/><path d="M4.8-10h10.4M10-12.2v4.4" stroke="#8d9297" stroke-width="0.6"/>`;
}

function potentiometer(props: Record<string, string>): string {
  const pos = Math.min(100, Math.max(0, Number(props.position ?? "50")));
  const angle = -135 + (270 * pos) / 100;
  let ticks = "";
  for (let i = 0; i <= 10; i++) ticks += `<path d="M20 2.7v2" stroke="#e9eef6" stroke-width="0.8" transform="rotate(${-135 + 27 * i} 20 17)"/>`;
  return `${leg(10, 30, 40)}${leg(20, 30, 40)}${leg(30, 30, 40)}
    <rect x="0.5" y="0" width="39" height="33" rx="2" fill="#2458b3"/><path d="M0.5 29.5h39V31q0 2-2 2h-35q-2 0-2-2z" fill="#000" opacity="0.22"/>
    ${ticks}<circle cx="20" cy="17" r="11.2" fill="#17408a"/><circle cx="20" cy="17" r="10" fill="#eceef0"/><circle cx="20" cy="17" r="7.6" fill="#d3d7da"/>
    <rect x="18.7" y="7.4" width="2.6" height="9" rx="1.2" fill="#d2281e" transform="rotate(${angle} 20 17)"/>`;
}

/** Classic 4-leg 6 mm tactile switch, legs straddling the channel. */
function pushButton(): string {
  const rivet = (x: number, y: number): string => `<circle cx="${x}" cy="${y}" r="1.9" fill="#2b2b2b"/>`;
  return `${leg(10, 8.5, 14, 4)}${leg(30, 8.5, 14, 4)}${leg(10, 36, 41.5, 4)}${leg(30, 36, 41.5, 4)}
    <rect x="6" y="11.5" width="28" height="27" rx="1.4" fill="#767a7d"/><rect x="7" y="12.4" width="26" height="25" rx="1" fill="#a4a8ab"/>
    ${rivet(10.4, 15.8)}${rivet(29.6, 15.8)}${rivet(10.4, 34.2)}${rivet(29.6, 34.2)}
    <circle cx="20" cy="25" r="9.4" fill="#55585a"/><circle cx="20" cy="25" r="8.2" fill="#26282a"/>
    <path d="M14.2 23.4a6.2 6.2 0 0 1 5-4.6" stroke="#fff" stroke-opacity="0.35" stroke-width="1.3" fill="none" stroke-linecap="round"/>`;
}

/** Small 2-leg tactile switch, one leg above and one below, so it sits
 *  across the centre channel of the breadboard. */
function pushButton2(): string {
  const rivet = (x: number, y: number): string => `<circle cx="${x}" cy="${y}" r="1.6" fill="#2b2b2b"/>`;
  return `${leg(15, 8.5, 16, 4)}${leg(15, 34, 41.5, 4)}
    <rect x="2.5" y="12.5" width="25" height="25" rx="1.2" fill="#767a7d"/><rect x="3.4" y="13.3" width="23.2" height="23.2" rx="0.9" fill="#a4a8ab"/>
    ${rivet(6.6, 16.6)}${rivet(23.4, 16.6)}${rivet(6.6, 33.4)}${rivet(23.4, 33.4)}
    <circle cx="15" cy="25" r="7.8" fill="#4a332a"/><circle cx="15" cy="25" r="6.6" fill="#7a5344"/>
    <path d="M10.4 23.8a5 5 0 0 1 4-3.6" stroke="#fff" stroke-opacity="0.35" stroke-width="1.2" fill="none" stroke-linecap="round"/>`;
}

function slideSwitch(props: Record<string, string>): string {
  const on = props.on === "1";
  const x = on ? 20.5 : 9.5;
  return `${leg(10, 18, 30)}${leg(20, 18, 30)}${leg(30, 18, 30)}
    <rect x="${x}" y="-1" width="10" height="10" rx="0.8" fill="#e8eaec" stroke="#8d9297" stroke-width="0.7"/><path d="M${x + 2.5} 0.6v6M${x + 5} 0.6v6M${x + 7.5} 0.6v6" stroke="#9aa0a5" stroke-width="0.9"/>
    <rect x="1" y="6" width="38" height="14" rx="1" fill="#26282a"/><rect x="1" y="6" width="38" height="2.4" rx="1" fill="#4b4f52"/>`;
}

/** Miniature toggle switch seen from above: a chrome lever on a round nut,
 *  leaning left (off, or common to 1) or right (on, or common to 2). */
function toggleBody(cx: number, cy: number, on: boolean, label: string, labelY: number): string {
  const tx = on ? cx + 10 : cx - 10;
  const ty = cy - 5;
  return `<circle cx="${cx}" cy="${cy}" r="6.2" fill="#8d9297"/><circle cx="${cx}" cy="${cy}" r="5" fill="#c3c7ca"/><circle cx="${cx}" cy="${cy}" r="3" fill="#8d9297"/>
    <path d="M${cx} ${cy}L${tx} ${ty}" stroke="#777c81" stroke-width="4.2" stroke-linecap="round"/><path d="M${cx} ${cy}L${tx} ${ty}" stroke="#e6e8ea" stroke-width="2.8" stroke-linecap="round"/>
    <circle cx="${tx}" cy="${ty}" r="2.9" fill="#777c81"/><circle cx="${tx}" cy="${ty}" r="2.2" fill="#f1f2f3"/>
    ${text(cx, labelY, label, 3.2, "#c3c7ca", 'text-anchor="middle" font-weight="700"')}`;
}

function toggleSwitch(kind: string, props: Record<string, string>): string {
  const on = props.on === "1";
  if (kind === "switch-dpdt") {
    const legs = [10, 20, 30].map((x) => leg(x, 7, 14) + leg(x, 36, 43)).join("");
    return `${legs}<rect x="1.5" y="12" width="37" height="26" rx="1.2" fill="#26282a"/><rect x="1.5" y="12" width="37" height="2" rx="1" fill="#4b4f52"/>
      ${text(6, 18.5, "1", 3.6, "#c3c7ca")}${text(31.7, 18.5, "2", 3.6, "#c3c7ca")}${toggleBody(20, 26, on, "DPDT", 36.4)}`;
  }
  const spdt = kind === "switch-spdt";
  const w = spdt ? 40 : 30;
  const legs = (spdt ? [10, 20, 30] : [10, 20]).map((x) => leg(x, 19, 30)).join("");
  return `${legs}<rect x="1" y="0.5" width="${w - 2}" height="20.5" rx="1.2" fill="#26282a"/><rect x="1" y="0.5" width="${w - 2}" height="2" rx="1" fill="#4b4f52"/>
    ${spdt ? "" : text(w - 8, 6.4, "ON", 3.2, "#c3c7ca", 'font-weight="700"')}${toggleBody(w / 2, 11, on, spdt ? "SPDT" : "SPST", 20.1)}`;
}

function transistor(label: string): string {
  // TO-92, seen from its flat side, with the names of the legs above them.
  const name = (x: number, n: string): string => text(x, 19, n, 4, "#d7dadc", 'text-anchor="middle" font-weight="700"');
  return `${bentLeg("M10 19V22.6L5 26.4V30")}${leg(15, 19, 30)}${bentLeg("M20 19V22.6L25 26.4V30")}
    <path d="M4.6 20.6V5.4Q4.6-1 11-1h8q6.4 0 6.4 6.4v15.2z" fill="#26282a"/><path d="M4.6 5.6V5.4Q4.6-1 11-1h8q6.4 0 6.4 6.4v.2z" fill="#44484b"/>
    ${text(15, 12, label, 5, "#ffffff", 'text-anchor="middle" font-weight="700"')}${name(8.6, "E")}${name(15, "B")}${name(21.4, "C")}`;
}

/** NTC thermistor: a small glossy disc with its value code. */
function thermistor(): string {
  return `<circle cx="10" cy="10" r="9.2" fill="#20462c"/><circle cx="10" cy="10" r="8.2" fill="#2c6340"/>
    <path d="M4.6 7.4a6.2 6.2 0 0 1 3-3.4" stroke="#fff" stroke-opacity="0.45" stroke-width="1.2" fill="none" stroke-linecap="round"/>
    ${text(10, 12, "103", 5.4, "#ffffff", 'text-anchor="middle" font-weight="700"')}${text(10, 16.4, "NTC", 3, "#cfe4d6", 'text-anchor="middle"')}`;
}

// ---------- Modules ----------

/** Segment shapes A..G of the 7-segment display; DP is a dot. */
/** Segments A..G of the digit, slightly slanted as on real displays. */
const SEGMENTS = ["M25 22.5h12", "M39.6 25l-0.7 12", "M38.6 43l-0.7 12", "M23.4 57.5h12", "M20.6 43l-0.7 12", "M21.6 25l-0.7 12", "M24.5 40h12"];
const SEG_DP = { x: 43, y: 57.5 };
/** An invisible box as large as the face, so that the digit keeps its place. */
const SEG_BOX = `<rect x="6" y="16" width="48" height="48" fill="none"/>`;

/** Small pin names printed along one edge of the display, one under each pin. */
const pinRow = (names: string[], y: number): string =>
  names.map((n, i) => text(10 + i * 10, y, n, 2.8, "#9a9a9a", 'text-anchor="middle"')).join("");

/** 0.5 inch 7-segment display (FND500 / FND507) with its pins showing at the top and bottom. */
function sevenSegment(commonAnode: boolean): string {
  // Unlit segments are pale grey on the dark face, so the digit shape is easy to see.
  const seg = (d: string): string => `<path d="${d}" stroke="#6b6b6b" stroke-width="3.6" stroke-linecap="round"/><path d="${d}" stroke="#8a8a8a" stroke-width="1.2" stroke-linecap="round" opacity="0.6"/>`;
  let pins = "";
  for (const x of [10, 20, 30, 40, 50]) pins += leg(x, 6, 16, 2.2) + leg(x, 64, 74, 2.2);
  return `${pins}<rect x="4" y="14" width="52" height="52" rx="1.5" fill="#2a2a2a"/><rect x="6" y="16" width="48" height="48" fill="#141414"/>
    <rect x="4" y="14" width="52" height="52" rx="1.5" fill="url(#g-shade-v)" opacity="0.35"/>
    <g class="readable">${SEG_BOX}${SEGMENTS.map(seg).join("")}<circle cx="${SEG_DP.x}" cy="${SEG_DP.y}" r="2" fill="#6b6b6b"/></g>
    ${vlabel(10.5, 40, commonAnode ? "FND507 · CA" : "FND500 · CC", 3.6, "#bdbdbd", "middle")}
    ${pinRow(["G", "F", "COM", "A", "B"], 19.8)}${pinRow(["E", "D", "COM", "C", "DP"], 63.2)}`;
}

function lcd(def: PartDef, props: Record<string, string>): string {
  // 16 x 2 character cells, each 5 x 8 dots.
  let cells = "";
  for (let r = 0; r < 2; r++) {
    for (let c = 0; c < 16; c++) {
      cells += `<rect x="${63.3 + c * 13.6}" y="${45 + r * 24}" width="11.4" height="19" fill="#ffffff" opacity="0.07"/>`;
    }
  }
  let s = `<rect x="0" y="0" width="320" height="140" rx="4" fill="#1f7a3a"/><rect x="0" y="0" width="320" height="140" rx="4" fill="url(#g-shade-v)" opacity="0.4"/>
    <circle cx="10" cy="10" r="5.5" fill="#e9eef0"/><circle cx="310" cy="10" r="5.5" fill="#e9eef0"/><circle cx="10" cy="130" r="5.5" fill="#e9eef0"/><circle cx="310" cy="130" r="5.5" fill="#e9eef0"/>
    <rect x="40" y="22" width="262" height="96" rx="3" fill="#202326"/>
    <rect x="50" y="34" width="242" height="72" rx="2" fill="url(#g-lcd-screen)"/>${cells}
    <rect x="50" y="34" width="242" height="72" rx="2" fill="url(#g-shade-v)" opacity="0.5"/>
    <rect x="2" y="47" width="16" height="46" rx="1" fill="#1d1d1d"/>
    ${text(22, 18, `I2C  ${esc(props.address ?? "0x27")}`, 7, "#d6efe0")}`;
  for (const p of def.pins) {
    s += malePin(p);
    s += text(p.x + 10, p.y + 2.6, p.name, 6, "#ffffff");
  }
  return s;
}

/** Text on the LCD, one character in each 5 x 8 cell. */
function lcdText(props: Record<string, string>): string {
  let s = "";
  [props.line1 ?? "", props.line2 ?? ""].forEach((line, r) => {
    [...line.slice(0, 16)].forEach((ch, c) => {
      if (ch !== " ") {
        s += `<text x="${69 + c * 13.6}" y="${60 + r * 24}" font-size="15" fill="#ffffff" text-anchor="middle" font-family="Consolas, monospace">${esc(ch)}</text>`;
      }
    });
  });
  return s;
}

function oled(def: PartDef): string {
  return `<rect x="0" y="0" width="60" height="60" rx="3" fill="#18386e"/><rect x="0" y="0" width="60" height="60" rx="3" fill="url(#g-shade-v)" opacity="0.4"/>
    <circle cx="4.5" cy="4.5" r="2.4" fill="#e9eef0"/><circle cx="55.5" cy="4.5" r="2.4" fill="#e9eef0"/><circle cx="4.5" cy="55.5" r="2.4" fill="#e9eef0"/><circle cx="55.5" cy="55.5" r="2.4" fill="#e9eef0"/>
    <rect x="4" y="17" width="52" height="36" rx="1" fill="#0c0c0e"/><rect x="7" y="20" width="46" height="28" fill="#000"/>
    ${def.pins.map((p) => malePin(p) + text(p.x, p.y - 6, p.name, 3.4, "#ffffff", 'text-anchor="middle"')).join("")}`;
}

function hcsr04(): string {
  // Two metal cans with a mesh in front: T sends the sound, R hears it.
  const can = (cx: number, letter: string): string =>
    `<circle cx="${cx}" cy="17" r="14.6" fill="#8d9297"/><circle cx="${cx}" cy="17" r="13.4" fill="#dadddf"/><circle cx="${cx}" cy="17" r="10.6" fill="#3d4144"/>
     <circle cx="${cx}" cy="17" r="9.4" fill="none" stroke="#6b7074" stroke-width="1.6" stroke-dasharray="1.3 1.1"/><circle cx="${cx}" cy="17" r="6.4" fill="none" stroke="#6b7074" stroke-width="1.6" stroke-dasharray="1.3 1.1"/><circle cx="${cx}" cy="17" r="3" fill="#6b7074"/>
     ${text(cx < 45 ? 2.2 : 87.8, 7, letter, 5, "#ffffff", `text-anchor="${cx < 45 ? "start" : "end"}" font-weight="700"`)}`;
  const names = ["VCC", "TRIG", "ECHO", "GND"].map((n, i) => text(30 + i * 10, 34, n, 3, "#ffffff", 'text-anchor="middle"')).join("");
  return `${leg(30, 34, 50)}${leg(40, 34, 50)}${leg(50, 34, 50)}${leg(60, 34, 50)}
    <rect x="0" y="0" width="90" height="36" rx="1.5" fill="#1f5fae"/>${can(18, "T")}${can(72, "R")}
    <rect x="38" y="4" width="14" height="6.4" rx="3.2" fill="#c3c7ca"/>${text(45, 18, "HC-SR04", 3.7, "#ffffff", 'text-anchor="middle" font-weight="700"')}${names}`;
}

function dht11(): string {
  // The blue case with its rows of openings.
  let holes = "";
  for (let y = 0; y < 7; y++) for (let x = 0; x < 3; x++) holes += `<rect x="${5 + x * 10.4}" y="${7 + y * 5}" width="9.2" height="2.7" rx="0.5"/>`;
  return `${leg(5, 46, 60)}${leg(15, 46, 60)}${leg(25, 46, 60)}${leg(35, 46, 60)}
    <rect x="-1" y="0" width="42" height="48" rx="2" fill="#1f6fb8"/><rect x="0.4" y="1.4" width="39.2" height="43" rx="1.4" fill="#3f97dd"/>
    <g fill="#174f86">${holes}</g><path d="M3 3.6h34" stroke="#fff" stroke-opacity="0.45" stroke-width="1.1" stroke-linecap="round"/>`;
}

function pir(): string {
  // The white lens is made of many small facets.
  return `${leg(20, 46, 60)}${leg(30, 46, 60)}${leg(40, 46, 60)}<rect x="0" y="14" width="60" height="34" rx="1.5" fill="#1f7a45"/>
    <rect x="4" y="30" width="52" height="7" rx="1" fill="#d9dbda"/><path d="M6 31a24 27 0 0 1 48 0z" fill="#f3f3f0"/>
    <path d="M12.6 14.4a24 27 0 0 1 34.8 0M7.6 23h44.8M30 4v27M19.6 7.4L15 31M40.4 7.4L45 31" stroke="#c9cbc8" stroke-width="0.8" fill="none"/>
    <path d="M12 21a18 20 0 0 1 9-12" stroke="#fff" stroke-width="2" stroke-linecap="round" fill="none"/>
    ${["VCC", "OUT", "GND"].map((n, i) => text(20 + i * 10, 44.6, n, 3.2, "#ffffff", 'text-anchor="middle"')).join("")}${text(5.6, 44.6, "PIR", 3.6, "#cfe9d8", 'font-weight="700"')}`;
}

/** IR obstacle sensor module: emitter and receiver on the left, trimmer, lights, 3-pin header. */
function irSensor(): string {
  const led3 = (y: number, c: string, line: string): string =>
    `<path d="M1 ${y - 3.2}h-11.4a3.2 3.2 0 0 0 0 6.4H1z" fill="${c}" stroke="${line}" stroke-width="0.7"/><rect x="-0.4" y="${y - 4}" width="2.4" height="8" fill="${line}"/>`;
  return `${leg(20, 23, 30)}${leg(30, 23, 30)}${leg(40, 23, 30)}<rect x="0" y="1" width="60" height="23" rx="1.4" fill="#1f5fae"/>
    ${led3(7.4, "#e3ecf5", "#9fb0c0")}${led3(17.2, "#26282a", "#111213")}
    <rect x="24" y="4" width="11" height="11" rx="1" fill="#3f7fe0" stroke="#dbe4f2" stroke-width="0.6"/><circle cx="29.5" cy="9.5" r="3.5" fill="#eceef0"/><path d="M27.2 9.5h4.6M29.5 7.2v4.6" stroke="#777c81" stroke-width="1"/>
    <rect x="7" y="5" width="12" height="9" rx="0.6" fill="#26282a"/><rect x="44" y="5" width="5" height="3.2" rx="0.6" fill="#ece7d6"/><rect x="44" y="12" width="5" height="3.2" rx="0.6" fill="#ece7d6"/>
    ${text(50.4, 7.9, "PWR", 3.1, "#ffffff")}${text(50.4, 14.9, "OBS", 3.1, "#ffffff")}
    ${text(20, 21.6, "VCC", 3.2, "#ffffff", 'text-anchor="middle"')}${text(30, 21.6, "GND", 3.2, "#ffffff", 'text-anchor="middle"')}${text(40, 21.6, "OUT", 3.2, "#ffffff", 'text-anchor="middle"')}`;
}

/** Buzzer seen from above: + leg on top, - leg below (0.3 inch apart). */
function buzzer(): string {
  const ring = (r: number): string => `<circle cx="15" cy="25" r="${r}" fill="none" stroke="#3b3e40" stroke-width="0.7"/>`;
  return `${leg(15, 8.5, 16, 4)}${leg(15, 34, 41.5, 4)}<circle cx="15" cy="25" r="13.6" fill="#17181a"/><circle cx="15" cy="25" r="12.4" fill="#292b2d"/>
    ${ring(9.6)}${ring(7)}<circle cx="15" cy="25" r="2.6" fill="#0a0a0a"/>
    <path d="M18.6 17.6h4.4M20.8 15.4v4.4" stroke="#fff" stroke-width="1.4"/><path d="M18.8 32.4h4" stroke="#b9bdc2" stroke-width="1.4"/>`;
}

/** The servo's white horn, turned to `deg`. */
function servoArm(deg: number): string {
  const { x, y } = SHAFT;
  const reach = 34;
  // A dark outline and holes keep the white horn visible on the white canvas.
  const hole = (t: number): string => `<circle cx="${x + reach * t}" cy="${y}" r="1.1" fill="#5a6066"/>`;
  const bar = (color: string, r: number, width: number): string =>
    `<circle cx="${x}" cy="${y}" r="${r}" fill="${color}"/><path d="M${x} ${y}h${reach}" stroke="${color}" stroke-width="${width}" stroke-linecap="round"/>`;
  return `<g class="servo-horn" transform="${armTurn(deg)}">${bar("#3a3f45", 10, 8.4)}${bar("#f2f2f2", 9, 6.4)}
    ${hole(0.55)}${hole(0.75)}${hole(0.95)}<circle cx="${x}" cy="${y}" r="2.4" fill="#c9cdd1" stroke="#5a6066" stroke-width="0.6"/></g>`;
}

/** A small servo seen from above. Its three wires end in a plug: brown is
 *  GND, red is +, orange is the signal. */
function servo(): string {
  const wire = (d: string, color: string): string =>
    `<path d="${d}" stroke="#000" stroke-opacity="0.28" stroke-width="3.1" fill="none"/><path d="${d}" stroke="${color}" stroke-width="2.3" fill="none"/>`;
  const slot = (x: number): string => `<rect x="${x - 2.2}" y="18.4" width="4.4" height="4.4" rx="0.8" fill="#050505"/><rect x="${x - 1}" y="19.6" width="2" height="2" fill="#c9a227"/>`;
  const screw = (x: number): string => `<circle cx="${x}" cy="30" r="2.3" fill="#eef1f4" stroke="#123f82" stroke-width="0.6"/>`;
  return `<rect x="-10" y="17" width="96" height="26" rx="1.8" fill="#164a94"/>${screw(-5.2)}${screw(81.2)}
    ${wire("M74 23H82Q88 23 90 17T97 11Q100 11 100 15", "#7b4a1e")}${wire("M74 19.6H80Q86 19.6 88 13.6T95 7.6H105Q110 7.6 110 13V15", "#d42a2a")}
    ${wire("M74 16.2H78Q84 16.2 86 10.2T93 4.2H114Q120 4.2 120 10V15", "#f07b16")}
    <rect x="0" y="12" width="76" height="36" rx="2.4" fill="#164a94"/><rect x="0.9" y="12.9" width="74.2" height="33.4" rx="1.8" fill="#2468c4"/>
    <path d="M4 15.2h68" stroke="#fff" stroke-opacity="0.45" stroke-width="1.2" stroke-linecap="round"/><path d="M36.5 13v33" stroke="#164a94" stroke-width="0.8"/>
    <rect x="41" y="17.4" width="30" height="26.4" rx="1" fill="#f3f4f5"/>${text(56, 28, "SG90", 8, "#1d4f9c", 'text-anchor="middle" font-weight="700"')}${text(56, 38.6, "SERVO", 5, "#5c6165", 'text-anchor="middle" letter-spacing="0.6"')}
    <g class="servo-arm">${servoArm(90)}</g>
    <rect x="94.6" y="14" width="30.8" height="14.4" rx="1.2" fill="#1b1c1e"/>${slot(100)}${slot(110)}${slot(120)}
    ${text(100, 27, "\u2212", 4.4, "#ffffff", 'text-anchor="middle" font-weight="700"')}${text(110, 27, "+", 4.4, "#ffffff", 'text-anchor="middle" font-weight="700"')}${text(120, 27, "S", 3.8, "#ffffff", 'text-anchor="middle" font-weight="700"')}`;
}

/** The fan on the motor's shaft, seen from the side. */
const FAN = `<ellipse cx="75" cy="21" rx="4" ry="15" fill="#9e2f1b"/><ellipse cx="75" cy="21" rx="3.1" ry="14.1" fill="#e2553b"/><rect x="73.4" y="7.4" width="3.2" height="7" rx="0.8" fill="#ffd34d"/>`;

function dcMotor(): string {
  return `${leg(10, 36, 50)}${leg(30, 36, 50)}<rect x="60" y="18.7" width="15" height="4.6" fill="${METAL}"/><rect x="60" y="18.7" width="15" height="1.5" fill="${METAL_LIGHT}"/>
    <rect x="0" y="4" width="64" height="34" rx="6" fill="#868c92"/><rect x="0.9" y="4.9" width="62.2" height="32.2" rx="5.2" fill="#c4c9cd"/>
    <path d="M12 31.4h51.1v0.5a5.2 5.2 0 0 1-5.2 5.2H12z" fill="#000" opacity="0.13"/><path d="M18 8.2h38" stroke="#fff" stroke-opacity="0.85" stroke-width="1.8" stroke-linecap="round"/>
    <path d="M12 4.9H6.1A5.2 5.2 0 0 0 .9 10.1v21.8a5.2 5.2 0 0 0 5.2 5.2H12z" fill="#efe9d8"/><path d="M12.4 4.6v32.8" stroke="#868c92" stroke-width="0.9"/>
    ${text(37, 22, "MOTOR", 7.4, "#3a3f44", 'text-anchor="middle" font-weight="700"')}${text(37, 29, "6 V DC", 4.8, "#5c6165", 'text-anchor="middle"')}
    <g class="motor-disc">${FAN}</g>`;
}

/** A relay module: the blue relay, its screw terminal and the three input pins. */
function relay(): string {
  const screw = (x: number): string => `<circle cx="${x}" cy="8.4" r="4" fill="#8a9096"/><circle cx="${x}" cy="8.4" r="3.3" fill="#d5d8da"/><path d="M${x - 2.4} 9.4l4.8-2" stroke="#6b7176" stroke-width="1.2"/>`;
  const name = (x: number, s: string): string => text(x, 64.6, s, 3.9, "#ffffff", 'text-anchor="middle" font-weight="600"');
  return `${leg(20, 66, 80)}${leg(30, 66, 80)}${leg(40, 66, 80)}
    <rect x="0" y="0" width="60" height="68" rx="2" fill="#123f82"/><rect x="0.9" y="0.9" width="58.2" height="66.2" rx="1.4" fill="#1d5bb0"/>
    <rect x="8" y="2.4" width="44" height="13" rx="1" fill="#2c8a48"/><path d="M8 13.2h44v1.2q0 1-1 1H9q-1 0-1-1z" fill="#000" opacity="0.2"/>${screw(17)}${screw(30)}${screw(43)}
    <rect x="8" y="18.6" width="44" height="31" rx="1.6" fill="#1560b0"/><rect x="8.8" y="19.4" width="42.4" height="29.4" rx="1.2" fill="#2d8ae8"/>
    <path d="M12 22h36" stroke="#fff" stroke-opacity="0.6" stroke-width="1.4" stroke-linecap="round"/><path d="M8.8 45h42.4v2.6q0 1.2-1.2 1.2H10q-1.2 0-1.2-1.2z" fill="#000" opacity="0.14"/>
    ${text(30, 34.6, "RELAY", 8, "#ffffff", 'text-anchor="middle" font-weight="700"')}${text(30, 41.4, "5 V", 5, "#e3effc", 'text-anchor="middle"')}
    <rect x="47" y="53" width="6" height="3.6" rx="0.7" fill="#e9e4d2"/>${name(20, "VCC")}${name(30, "GND")}${name(40, "IN")}`;
}

/** A DIP chip, pin 1 at the bottom left. Each pin has its name printed
 *  beside it so students can wire it without a datasheet. */
function dipChip(def: PartDef, subtitle: string): string {
  const w = def.width;
  const h = def.height;
  const mid = h / 2;
  const big = h >= 60;
  let s = def.pins.map((p) => `<rect x="${p.x - 1.6}" y="${p.y < mid ? p.y - 1.5 : p.y - 3}" width="3.2" height="4.5" fill="${METAL}"/>`).join("");
  s += `<rect x="0" y="8" width="${w}" height="${h - 16}" rx="2" fill="url(#g-black)"/>
    <path d="M0 ${mid - 6}C8 ${mid - 6} 8 ${mid + 6} 0 ${mid + 6}Z" fill="#141618"/>`;
  if (big) {
    s += `<circle cx="7" cy="${h - 16}" r="2.2" fill="#2a2d30"/>
    ${text(w / 2, 37, def.name, 9, "#d4d4d4", 'text-anchor="middle" font-family="Consolas, monospace" font-weight="700"')}
    ${text(w / 2, 45.5, subtitle, 4.6, "#9a9a9a", 'text-anchor="middle"')}`;
  } else {
    s += text(w / 2 + 4, mid + 2.6, def.name, 7, "#d4d4d4", 'text-anchor="middle" font-family="Consolas, monospace" font-weight="700"');
  }
  for (const p of def.pins) {
    const top = p.y < mid;
    s += text(p.x, top ? 14.5 : h - 12, p.name.replace(/^(GND|VCC)\.\d$/, "$1"), 2.9, "#bdbdbd", 'text-anchor="middle"');
  }
  return s;
}

/** A 40-pin 8051 chip. */
function dip40(def: PartDef): string {
  return dipChip(def, def.kind.endsWith("52") ? "8052 · 8 KB" : "8051 · 4 KB");
}

/** ATmega128 (64-pin TQFP) soldered on a blue adapter board with two rows
 *  of 32 header pins. */
function avrAdapter(def: PartDef): string {
  const w = def.width;
  let s = `<rect x="0" y="0" width="${w}" height="${def.height}" rx="3" fill="#1d5fc2"/>
    <rect x="0" y="0" width="${w}" height="${def.height}" rx="3" fill="url(#g-shade-v)" opacity="0.35"/>`;
  s += def.pins.map((p) => malePin(p)).join("");
  // The chip: 14 mm square, turned 45 degrees as on most adapter boards.
  let leads = "";
  for (let i = 0; i < 16; i++) {
    const t = -17 + i * 2.27;
    leads += `<rect x="${t - 0.5}" y="-21.5" width="1" height="3.5" fill="${METAL}"/><rect x="${t - 0.5}" y="18" width="1" height="3.5" fill="${METAL}"/>`;
    leads += `<rect x="-21.5" y="${t - 0.5}" width="3.5" height="1" fill="${METAL}"/><rect x="18" y="${t - 0.5}" width="3.5" height="1" fill="${METAL}"/>`;
  }
  s += `<g transform="translate(${w / 2} 50) rotate(45)">${leads}<rect x="-18.5" y="-18.5" width="37" height="37" rx="1" fill="url(#g-black)"/>
    <circle cx="-14" cy="14" r="1.6" fill="#2a2d30"/></g>
    ${text(w / 2, 52, "ATMEGA128", 5, "#d4d4d4", 'text-anchor="middle" font-family="Consolas, monospace" font-weight="700"')}`;
  for (const p of def.pins) {
    const top = p.y < 50;
    s += text(p.x, top ? 15.5 : def.height - 11, p.name.replace(/^(GND|VCC)\.\d$/, "$1"), 2.9, "#ffffff", 'text-anchor="middle"');
  }
  return s;
}

/** HC-49 quartz crystal: a silver can with the frequency on it. */
function crystal(props: Record<string, string>): string {
  const mhz = props.mhz ?? "11.0592";
  return `${leg(10, 0, 12)}${leg(20, 0, 12)}
    <rect x="-2" y="8.6" width="34" height="18.4" rx="7" fill="#8f9498"/><rect x="0.4" y="9.6" width="29.2" height="15" rx="6" fill="#d5d8da"/>
    <path d="M6 11.6h18" stroke="#fff" stroke-width="1.2" stroke-linecap="round"/>
    ${text(15, 19.6, mhz, mhz.length > 5 ? 5 : 6, "#3a3d40", 'text-anchor="middle" font-weight="700"')}${text(15, 23.2, "MHz", 2.8, "#5c6165", 'text-anchor="middle"')}`;
}

/** Crystal with its two 22 pF capacitors moulded into one 3-leg part (X, X, GND). */
function crystalCaps(props: Record<string, string>): string {
  const mhz = props.mhz ?? "16";
  return `${leg(5, 0, 12)}${leg(15, 0, 12)}${leg(25, 0, 12)}
    <rect x="-1" y="8.6" width="32" height="19" rx="2.4" fill="#2a64ab"/><path d="M-1 24.4h32v.8q0 2.4-2.4 2.4H1.4Q-1 27.6-1 25.2z" fill="#000" opacity="0.2"/>
    <path d="M2 10.6h26" stroke="#fff" stroke-opacity="0.45" stroke-width="1.1" stroke-linecap="round"/>
    ${text(15, 18, mhz, mhz.length > 5 ? 5 : 6, "#ffffff", 'text-anchor="middle" font-weight="700"')}${text(15, 23.4, "MHz · 22 pF", 3.6, "#dbe8f6", 'text-anchor="middle"')}`;
}

/** Development board: the chip with its crystal, two 22 pF capacitors, reset
 *  button and power LED, and every port brought out to labelled header pins. */
function devBoard(def: PartDef, props: Record<string, string>): string {
  const w = def.width;
  const h = def.height;
  const chip =
    def.kind === "dev-8051"
      ? (props.chip ?? "at89s52").toUpperCase()
      : def.kind === "dev-atmega16"
        ? props.chip === "atmega32"
          ? "ATMEGA32"
          : "ATMEGA16"
        : def.kind === "dev-atmega8"
          ? "ATMEGA8"
          : "ATMEGA128";
  const mhz = props.mhz ?? "16";
  const pcb = def.kind === "dev-8051" ? "#1f6e43" : "#1d4f9c";
  let s = `<rect x="0" y="0" width="${w}" height="${h}" rx="4" fill="${pcb}"/>
    <rect x="0" y="0" width="${w}" height="${h}" rx="4" fill="url(#g-shade-v)" opacity="0.35"/>
    <rect x="3" y="3" width="${w - 6}" height="${h - 6}" rx="3" fill="none" stroke="#ffffff" stroke-opacity="0.25" stroke-width="0.6"/>`;
  // Header pins with their names: top row names below the pins, bottom row names above.
  for (const q of def.pins) {
    const top = q.y < h / 2;
    s += malePin(q) + text(q.x, top ? q.y + 10 : q.y - 7, q.name.replace(/^GND\.\d$/, "GND"), 3, "#ffffff", 'text-anchor="middle"');
  }
  const cy = h / 2;
  // USB socket on the left edge (power while simulating).
  s += `<rect x="-4" y="${cy - 9}" width="16" height="18" rx="1.5" fill="url(#g-silver)" stroke="#7d848a" stroke-width="0.5"/>
    <rect x="-2" y="${cy - 5}" width="9" height="10" fill="#3a3d40"/>
    ${text(20, cy + 17, "USB 5V", 3.4, "#ffffff", 'text-anchor="middle"')}`;
  // Power LED.
  s += `<rect x="26" y="${cy - 12}" width="6" height="4" rx="0.8" fill="#ff3b30"/><rect x="26" y="${cy - 12}" width="6" height="4" rx="0.8" fill="url(#g-gloss)" opacity="0.5"/>
    ${text(29, cy - 14, "PWR", 3, "#ffffff", 'text-anchor="middle"')}`;
  // Reset button.
  s += `<rect x="22" y="${cy - 3}" width="14" height="14" rx="1.5" fill="url(#g-silver)"/><circle cx="29" cy="${cy + 4}" r="4.2" fill="#1e1f21"/>
    ${text(29, cy + 22, "RESET", 3.2, "#ffffff", 'text-anchor="middle"')}`;
  // The chip in the middle.
  const cw = Math.min(w - 120, def.kind === "dev-atmega8" ? 70 : def.kind === "dev-atmega128" ? 46 : 100);
  const cx = def.kind === "dev-atmega128" ? w / 2 - 10 : 50 + (w - 110 - cw) / 2;
  if (def.kind === "dev-atmega128") {
    s += `<g transform="translate(${cx} ${cy}) rotate(45)"><rect x="-17" y="-17" width="34" height="34" rx="1" fill="url(#g-black)"/><circle cx="-13" cy="13" r="1.5" fill="#2a2d30"/></g>
      ${text(cx, cy + 1.6, chip, 4.6, "#d4d4d4", 'text-anchor="middle" font-family="Consolas, monospace" font-weight="700"')}`;
  } else {
    s += `<rect x="${cx}" y="${cy - 13}" width="${cw}" height="26" rx="2" fill="url(#g-black)"/>
      <path d="M${cx} ${cy - 5}C${cx + 7} ${cy - 5} ${cx + 7} ${cy + 5} ${cx} ${cy + 5}Z" fill="#141618"/>
      ${text(cx + cw / 2 + 3, cy + 2.4, chip, 6.4, "#d4d4d4", 'text-anchor="middle" font-family="Consolas, monospace" font-weight="700"')}`;
  }
  // Crystal and its two capacitors on the right.
  const xx = w - 48;
  s += `<rect x="${xx}" y="${cy - 16}" width="30" height="13" rx="6.5" fill="url(#g-silver)" stroke="#8a9096" stroke-width="0.5"/>
    ${text(xx + 15, cy - 7.6, mhz, mhz.length > 5 ? 4.2 : 5, "#3a3d40", 'text-anchor="middle" font-weight="700"')}
    <ellipse cx="${xx + 7}" cy="${cy + 7}" rx="5" ry="4.6" fill="#e0a12b"/>${text(xx + 7, cy + 8.6, "22", 4, "#5a3a0a", 'text-anchor="middle" font-weight="700"')}
    <ellipse cx="${xx + 23}" cy="${cy + 7}" rx="5" ry="4.6" fill="#e0a12b"/>${text(xx + 23, cy + 8.6, "22", 4, "#5a3a0a", 'text-anchor="middle" font-weight="700"')}
    ${text(xx + 15, cy + 19, "22 pF x 2", 3.2, "#ffffff", 'text-anchor="middle"')}`;
  return s;
}

/** Ceramic disc capacitor with its value code (22 pF = "22", 100 nF = "104"). */
function ceramicCap(props: Record<string, string>): string {
  const pf = Number(props.pf ?? "22");
  const code = pf < 100 ? String(pf) : `${String(pf).slice(0, 2)}${String(pf).length - 2}`;
  return `${bentLeg("M5 0V9.4L7.6 14")}${bentLeg("M15 0V9.4L12.4 14")}
    <path d="M10 10.6c1.6 0 2.4 1.2 4 1.6a9.4 9 0 1 1-8 0c1.6-.4 2.4-1.6 4-1.6z" fill="#d98a1f"/><path d="M3.4 24.6a7.6 7.6 0 0 0 13.2 0a9.4 9 0 0 1-13.2 0z" fill="#000" opacity="0.16"/>
    <path d="M4 18.8a6.4 6.4 0 0 1 2.6-3.6" stroke="#fff" stroke-opacity="0.6" stroke-width="1.2" fill="none" stroke-linecap="round"/>
    ${text(10, 23, code, code.length > 2 ? 5.4 : 6.6, "#4a2c06", 'text-anchor="middle" font-weight="700"')}`;
}

/** 16x2 LCD module without a backpack: 16 pins along the bottom edge. */
function lcdParallel(def: PartDef): string {
  let cells = "";
  for (let r = 0; r < 2; r++) {
    for (let c = 0; c < 16; c++) {
      cells += `<rect x="${63.3 + c * 13.6}" y="${45 + r * 24}" width="11.4" height="19" fill="#ffffff" opacity="0.07"/>`;
    }
  }
  let s = `<rect x="0" y="0" width="320" height="136" rx="4" fill="#1f7a3a"/><rect x="0" y="0" width="320" height="136" rx="4" fill="url(#g-shade-v)" opacity="0.4"/>
    <circle cx="10" cy="10" r="5.5" fill="#e9eef0"/><circle cx="310" cy="10" r="5.5" fill="#e9eef0"/><circle cx="10" cy="126" r="5.5" fill="#e9eef0"/><circle cx="310" cy="126" r="5.5" fill="#e9eef0"/>
    <rect x="40" y="22" width="262" height="96" rx="3" fill="#202326"/>
    <rect x="50" y="34" width="242" height="72" rx="2" fill="url(#g-lcd-screen)"/>${cells}
    <rect x="50" y="34" width="242" height="72" rx="2" fill="url(#g-shade-v)" opacity="0.5"/>
    <rect x="${(def.pins[0]?.x ?? 30) - 5}" y="132" width="${def.pins.length * 10}" height="8" fill="#1d1d1d"/>`;
  for (const p of def.pins) {
    s += `<circle cx="${p.x}" cy="${p.y - 4}" r="2.2" fill="#d9b44a"/>`;
    s += vlabel(p.x, 128, p.name, 4.4, "#ffffff", "start");
  }
  return s;
}

function battery(props: Record<string, string>): string {
  const volts = `${props.volts ?? "9"}V`;
  return `<rect x="4" y="10" width="52" height="78" rx="4" fill="url(#g-black)"/><rect x="4" y="10" width="52" height="28" rx="4" fill="#e8a317"/>
    <rect x="4" y="10" width="52" height="28" rx="4" fill="url(#g-gloss)" opacity="0.5"/>
    <rect x="13" y="1" width="14" height="10" rx="2" fill="url(#g-silver)"/><rect x="33" y="1" width="14" height="10" rx="2" fill="url(#g-silver)"/>
    ${text(20, 30, "+", 10, "#2b2b2b", 'text-anchor="middle" font-weight="700"')}${text(40, 30, "−", 10, "#2b2b2b", 'text-anchor="middle" font-weight="700"')}
    ${text(30, 68, volts, volts.length > 3 ? 12 : 16, "#ffffff", 'text-anchor="middle" font-weight="700"')}`;
}

/** A cell lying in a black holder, with + and − terminals on top. */
function cellHolder(kind: string): string {
  const li = kind === "cell-18650";
  const wrap = li ? "#2f6fd6" : "#1b1b1b";
  const band = li ? "#1f4fa3" : "#d8a219";
  const label = li ? "3.7V 18650" : "1.5V AA";
  const sub = li ? "2500 mAh" : "ALKALINE";
  return `<rect x="0" y="4" width="90" height="26" rx="2" fill="url(#g-black)"/>
    <rect x="9" y="8" width="70" height="18" rx="3" fill="${wrap}"/><rect x="9" y="8" width="18" height="18" rx="3" fill="${band}"/>
    <rect x="9" y="8" width="70" height="18" rx="3" fill="url(#g-gloss)" opacity="0.45"/>
    <rect x="5" y="13" width="4" height="8" rx="1" fill="url(#g-silver)"/><rect x="79" y="10" width="3" height="14" rx="1" fill="url(#g-silver)"/>
    <rect x="7" y="0" width="6" height="6" rx="1" fill="#d12f2f"/><rect x="77" y="0" width="6" height="6" rx="1" fill="#222"/>
    ${text(18, 20, "+", 9, "#ffffff", 'text-anchor="middle" font-weight="700"')}${text(72, 20, "−", 9, "#ffffff", 'text-anchor="middle" font-weight="700"')}
    ${text(50, 16.5, label, 6, "#ffffff", 'text-anchor="middle" font-weight="700"')}${text(50, 23.5, sub, 4.4, "#e8e8e8", 'text-anchor="middle"')}`;
}

/** USB power bank with a 5 V output. */
function powerBank(): string {
  return `<rect x="0" y="6" width="80" height="44" rx="6" fill="#e9ecef"/><rect x="0" y="6" width="80" height="44" rx="6" fill="url(#g-shade-v)" opacity="0.25"/>
    <rect x="22" y="2" width="36" height="8" rx="1.5" fill="url(#g-silver)" stroke="#8a9096" stroke-width="0.5"/><rect x="25" y="4" width="30" height="3" fill="#2a2a2a"/>
    <rect x="27" y="0" width="6" height="5" rx="1" fill="#d12f2f"/><rect x="47" y="0" width="6" height="5" rx="1" fill="#222"/>
    ${text(30, 17, "+5V", 4.6, "#333333", 'text-anchor="middle" font-weight="700"')}${text(50, 17, "GND", 4.6, "#333333", 'text-anchor="middle" font-weight="700"')}
    ${text(40, 31, "POWER BANK", 6.4, "#333333", 'text-anchor="middle" font-weight="700"')}${text(40, 40, "5V ⎓ 2.1A", 5.2, "#555555", 'text-anchor="middle"')}
    ${[0, 1, 2, 3].map((i) => `<circle cx="${31 + i * 6}" cy="45" r="1.4" fill="#4c9be8"/>`).join("")}`;
}

/** A turnable knob of the bench supply; `frac` (0..1) sets where its pointer stands. */
function knob(cx: number, prop: string, frac: number, label: string): string {
  const ang = -135 + 270 * Math.min(1, Math.max(0, frac));
  let ticks = "";
  for (let i = 0; i <= 10; i++) {
    const t = ((-135 + 27 * i - 90) * Math.PI) / 180;
    ticks += `<path d="M${(cx + 10.5 * Math.cos(t)).toFixed(2)} ${(56 + 10.5 * Math.sin(t)).toFixed(2)}L${(cx + 12 * Math.cos(t)).toFixed(2)} ${(56 + 12 * Math.sin(t)).toFixed(2)}" stroke="#666" stroke-width="0.5"/>`;
  }
  return `${ticks}<g class="supply-knob" data-knob="${prop}"><title>Drag up or right to turn ${label.toLowerCase()} up (the mouse wheel works too)</title>
    <circle cx="${cx}" cy="56" r="9.4" fill="url(#g-black)"/><circle cx="${cx}" cy="56" r="7" fill="#2b2e31"/>
    <path d="M${cx} 56V48.2" stroke="#f2f2f2" stroke-width="1.6" stroke-linecap="round" transform="rotate(${ang.toFixed(1)} ${cx} 56)"/></g>
    ${text(cx, 72, label, 4.4, "#333333", 'text-anchor="middle"')}`;
}

/** Bench power supply: display, two knobs and the + and − terminals on top. */
function dcSupply(props: Record<string, string>): string {
  const v = Number(props.volts ?? "5");
  const a = Number(props.current ?? "1");
  return `<rect x="0" y="6" width="110" height="74" rx="4" fill="#d9dde1"/><rect x="0" y="6" width="110" height="74" rx="4" fill="url(#g-shade-v)" opacity="0.3"/>
    <rect x="6" y="14" width="98" height="26" rx="2" fill="#10261a"/>
    ${text(105, 77, "DC POWER SUPPLY", 4.2, "#333333", 'text-anchor="end" font-weight="700"')}
    ${knob(26, "volts", v / 30, "VOLTS")}${knob(54, "current", a / 5, "CURRENT")}
    <rect x="34" y="0" width="12" height="9" rx="2" fill="#d12f2f"/><rect x="64" y="0" width="12" height="9" rx="2" fill="#222"/>
    <circle cx="86" cy="52" r="2" fill="#2a4a2a"/><circle cx="86" cy="62" r="2" fill="#4a2a2a"/>
    ${text(91, 54, "CV", 4.4, "#333333")}${text(91, 64, "CC", 4.4, "#333333")}
    <g class="supply-set">${text(55, 26, `${v.toFixed(v < 10 ? 2 : 1)} V`, 9, "#5dff8a", 'text-anchor="end" font-family="Consolas, monospace"')}${text(100, 26, `${a.toFixed(2)} A`, 9, "#5dff8a", 'text-anchor="end" font-family="Consolas, monospace"')}
    ${text(55, 36, "SET", 4.6, "#7fbf8f", 'text-anchor="end"')}${text(100, 36, "LIMIT", 4.6, "#7fbf8f", 'text-anchor="end"')}</g>`;
}

// ---------- Boards ----------

/** Label shown on the Uno beside each header pin, as printed on the board. */
function unoLabel(name: string): string {
  const base = name.replace(/\.\d+$/, "");
  const m = /^D(\d+)$/.exec(base);
  if (m) {
    const n = Number(m[1]);
    const pwm = [3, 5, 6, 9, 10, 11].includes(n);
    if (n === 1) return "TX→1";
    if (n === 0) return "RX←0";
    return `${pwm ? "~" : ""}${n}`;
  }
  return base;
}

function uno(def: PartDef, smdChip: boolean): string {
  const outline = "M6 0H256L262 6V30L270 38V176L262 184V204Q262 210 256 210H6Q0 210 0 204V6Q0 0 6 0Z";
  let s = `<path d="${outline}" fill="url(#g-uno)"/><path d="${outline}" fill="none" stroke="#136170" stroke-width="1"/>
    <circle cx="54" cy="12" r="4.5" fill="#ffffff"/><circle cx="250" cy="77" r="4.5" fill="#ffffff"/><circle cx="66" cy="199" r="4.5" fill="#ffffff"/><circle cx="252" cy="158" r="4.5" fill="#ffffff"/>`;
  // USB-B socket and DC barrel jack on the left edge.
  s += `<rect x="-12" y="36" width="50" height="52" rx="1.5" fill="url(#g-silver)" stroke="#8a9096" stroke-width="0.6"/>
    <rect x="-12" y="44" width="10" height="36" fill="#b9bec3"/>
    <rect x="-8" y="158" width="52" height="30" rx="2" fill="url(#g-black)"/><rect x="-8" y="160" width="20" height="26" fill="#0e0e0f"/>`;
  // Reset button, voltage regulator, capacitors.
  s += `<rect x="12" y="4" width="18" height="18" rx="1.5" fill="url(#g-silver)"/><circle cx="21" cy="13" r="5.6" fill="#c0272d"/><circle cx="20" cy="11.6" r="2" fill="#ffffff" opacity="0.3"/>
    ${text(21, 30, "RESET", 5, "#ffffff", 'text-anchor="middle"')}
    <rect x="22" y="128" width="20" height="24" fill="url(#g-black)"/><rect x="14" y="132" width="8" height="4" fill="#b9bec3"/><rect x="14" y="140" width="8" height="4" fill="#b9bec3"/><rect x="14" y="148" width="8" height="4" fill="#b9bec3"/>
    <circle cx="72" cy="174" r="10" fill="url(#g-silver)"/><path d="M62 176a10 10 0 0 0 20 0z" fill="#202224"/>
    <circle cx="96" cy="174" r="10" fill="url(#g-silver)"/><path d="M86 176a10 10 0 0 0 20 0z" fill="#202224"/>`;
  // ICSP headers (2 x 3 pins).
  const icsp = (x: number, y: number, vertical: boolean): string => {
    let g = `<rect x="${x - 6}" y="${y - 6}" width="${vertical ? 22 : 32}" height="${vertical ? 32 : 22}" fill="#1d1d1d"/>`;
    for (let i = 0; i < 3; i++)
      for (let j = 0; j < 2; j++) {
        const px = vertical ? x + j * 10 : x + i * 10;
        const py = vertical ? y + i * 10 : y + j * 10;
        g += `<rect x="${px - 1.7}" y="${py - 1.7}" width="3.4" height="3.4" fill="url(#g-gold)"/>`;
      }
    return g;
  };
  s += icsp(62, 37, false) + text(72, 60, "ICSP2", 4.6, "#ffffff", 'text-anchor="middle"');
  s += icsp(246, 92, true) + vlabel(236.6, 102, "ICSP", 4.6, "#ffffff", "middle");
  // USB-to-serial chip and status LEDs.
  s += `<rect x="62" y="64" width="20" height="20" fill="url(#g-black)"/>
    <rect x="114" y="44" width="7" height="4" rx="0.6" fill="#fff6d5"/>${text(110, 47.6, "L", 5, "#ffffff", 'text-anchor="end"')}
    <rect x="114" y="62" width="7" height="4" rx="0.6" fill="#fff6d5"/>${text(110, 65.6, "TX", 5, "#ffffff", 'text-anchor="end"')}
    <rect x="114" y="70" width="7" height="4" rx="0.6" fill="#fff6d5"/>${text(110, 73.6, "RX", 5, "#ffffff", 'text-anchor="end"')}
    <rect x="232" y="64" width="7" height="4" rx="0.6" fill="#fff6d5"/>${text(242, 67.6, "ON", 5, "#ffffff")}`;
  // Board name.
  s += `<rect x="180" y="44" width="50" height="20" rx="10" fill="none" stroke="#ffffff" stroke-width="1.6"/>
    ${text(205, 59, "UNO", 15, "#ffffff", 'text-anchor="middle" font-weight="600"')}${text(205, 76, smdChip ? "R3 SMD" : "R3", 6, "#ffffff", 'text-anchor="middle"')}`;
  // Main microcontroller.
  if (smdChip) {
    s += `<g transform="rotate(45 186 140)"><rect x="174" y="128" width="24" height="24" fill="url(#g-black)"/>
      ${[0, 1, 2, 3, 4, 5].map((i) => `<rect x="${176 + i * 3.6}" y="125" width="1.4" height="3" fill="#c9cdd1"/><rect x="${176 + i * 3.6}" y="152" width="1.4" height="3" fill="#c9cdd1"/><rect x="171" y="${130 + i * 3.6}" width="3" height="1.4" fill="#c9cdd1"/><rect x="198" y="${130 + i * 3.6}" width="3" height="1.4" fill="#c9cdd1"/>`).join("")}</g>
      ${smd(130, 120, 6, 3)}${smd(130, 128, 6, 3)}${smd(222, 120, 6, 3)}`;
  } else {
    s += `${[...Array(14).keys()].map((i) => `<rect x="${112 + i * 10}" y="131" width="3" height="3" fill="#c9cdd1"/><rect x="${112 + i * 10}" y="156" width="3" height="3" fill="#c9cdd1"/>`).join("")}
      <rect x="108" y="134" width="146" height="22" rx="1.5" fill="url(#g-black)"/><path d="M108 141a4 4 0 0 1 0 8z" fill="#141414"/>`;
  }
  s += smd(140, 96, 6, 3) + smd(150, 96, 6, 3) + smd(48, 110, 6, 3);
  // Header strips and their printed labels.
  s += `<rect x="70" y="4" width="104" height="12" fill="#1d1d1d"/><rect x="176" y="4" width="84" height="12" fill="#1d1d1d"/>
    <rect x="108" y="194" width="84" height="12" fill="#1d1d1d"/><rect x="196" y="194" width="64" height="12" fill="#1d1d1d"/>`;
  s += socket(114, 200);
  for (const p of def.pins) {
    s += socket(p.x, p.y);
    const top = p.y < 105;
    s += vlabel(p.x, top ? p.y + 8 : p.y - 8, unoLabel(p.name), 4.4, "#ffffff", top ? "end" : "start");
  }
  s += `<path d="M118 36H262" stroke="#ffffff" stroke-width="0.8"/>${text(240, 34, "DIGITAL (PWM= ~)", 4.6, "#ffffff", 'text-anchor="middle"')}
    <path d="M120 174H190M200 174H260" stroke="#ffffff" stroke-width="0.8"/>${text(176, 172, "POWER", 4.6, "#ffffff", 'text-anchor="middle"')}${text(244, 172, "ANALOG IN", 4.6, "#ffffff", 'text-anchor="middle"')}`;
  return s;
}

/** Label printed on the Mega beside each header pin. */
function megaLabel(name: string): string {
  const base = name.replace(/\.\d+$/, "");
  const m = /^D(\d+)$/.exec(base);
  if (!m) return base;
  const n = Number(m[1]);
  const named: Record<number, string> = {
    0: "RX0←0", 1: "TX0→1", 14: "TX3 14", 15: "RX3 15", 16: "TX2 16", 17: "RX2 17",
    18: "TX1 18", 19: "RX1 19", 20: "SDA 20", 21: "SCL 21",
  };
  if (named[n]) return named[n];
  const pwm = (n >= 2 && n <= 13) || (n >= 44 && n <= 46);
  return `${pwm ? "~" : ""}${n}`;
}

/** Arduino Mega 2560: the Uno's headers plus the communication header, A8 to
 * A15 and the double header 22 to 53 at the right end. */
function mega(def: PartDef): string {
  const outline = "M6 0H394Q400 0 400 6V204Q400 210 394 210H6Q0 210 0 204V6Q0 0 6 0Z";
  let s = `<path d="${outline}" fill="url(#g-uno)"/><path d="${outline}" fill="none" stroke="#136170" stroke-width="1"/>
    <circle cx="54" cy="12" r="4.5" fill="#ffffff"/><circle cx="66" cy="199" r="4.5" fill="#ffffff"/><circle cx="356" cy="12" r="4.5" fill="#ffffff"/><circle cx="332" cy="160" r="4.5" fill="#ffffff"/>`;
  // USB-B socket and DC barrel jack on the left edge.
  s += `<rect x="-12" y="36" width="50" height="52" rx="1.5" fill="url(#g-silver)" stroke="#8a9096" stroke-width="0.6"/>
    <rect x="-12" y="44" width="10" height="36" fill="#b9bec3"/>
    <rect x="-8" y="158" width="52" height="30" rx="2" fill="url(#g-black)"/><rect x="-8" y="160" width="20" height="26" fill="#0e0e0f"/>`;
  // Reset button, regulator, capacitors, crystal.
  s += `<rect x="12" y="4" width="18" height="18" rx="1.5" fill="url(#g-silver)"/><circle cx="21" cy="13" r="5.6" fill="#c0272d"/><circle cx="20" cy="11.6" r="2" fill="#ffffff" opacity="0.3"/>
    ${text(21, 30, "RESET", 5, "#ffffff", 'text-anchor="middle"')}
    <rect x="22" y="128" width="20" height="24" fill="url(#g-black)"/><rect x="14" y="132" width="8" height="4" fill="#b9bec3"/><rect x="14" y="140" width="8" height="4" fill="#b9bec3"/><rect x="14" y="148" width="8" height="4" fill="#b9bec3"/>
    <circle cx="72" cy="174" r="10" fill="url(#g-silver)"/><path d="M62 176a10 10 0 0 0 20 0z" fill="#202224"/>
    <circle cx="96" cy="174" r="10" fill="url(#g-silver)"/><path d="M86 176a10 10 0 0 0 20 0z" fill="#202224"/>
    <rect x="300" y="118" width="22" height="9" rx="4.5" fill="url(#g-silver)" stroke="#8a9096" stroke-width="0.5"/>${text(311, 135, "16MHz", 4, "#ffffff", 'text-anchor="middle"')}`;
  // ICSP headers (2 x 3 pins): one for the USB chip, one for the ATmega2560.
  const icsp = (x: number, y: number, vertical: boolean): string => {
    let g = `<rect x="${x - 6}" y="${y - 6}" width="${vertical ? 22 : 32}" height="${vertical ? 32 : 22}" fill="#1d1d1d"/>`;
    for (let i = 0; i < 3; i++)
      for (let j = 0; j < 2; j++) {
        const px = vertical ? x + j * 10 : x + i * 10;
        const py = vertical ? y + i * 10 : y + j * 10;
        g += `<rect x="${px - 1.7}" y="${py - 1.7}" width="3.4" height="3.4" fill="url(#g-gold)"/>`;
      }
    return g;
  };
  s += icsp(62, 37, false) + text(72, 60, "ICSP2", 4.6, "#ffffff", 'text-anchor="middle"');
  s += icsp(340, 92, true) + vlabel(330.6, 102, "ICSP", 4.6, "#ffffff", "middle");
  // USB-to-serial chip (ATmega16U2) and status LEDs.
  s += `<rect x="62" y="64" width="20" height="20" fill="url(#g-black)"/>
    <rect x="114" y="44" width="7" height="4" rx="0.6" fill="#fff6d5"/>${text(110, 47.6, "L", 5, "#ffffff", 'text-anchor="end"')}
    <rect x="114" y="62" width="7" height="4" rx="0.6" fill="#fff6d5"/>${text(110, 65.6, "TX", 5, "#ffffff", 'text-anchor="end"')}
    <rect x="114" y="70" width="7" height="4" rx="0.6" fill="#fff6d5"/>${text(110, 73.6, "RX", 5, "#ffffff", 'text-anchor="end"')}
    <rect x="232" y="64" width="7" height="4" rx="0.6" fill="#fff6d5"/>${text(242, 67.6, "ON", 5, "#ffffff")}`;
  // Board name.
  s += `<rect x="134" y="50" width="80" height="20" rx="10" fill="none" stroke="#ffffff" stroke-width="1.6"/>
    ${text(174, 65, "MEGA", 15, "#ffffff", 'text-anchor="middle" font-weight="600"')}${text(174, 82, "2560 R3", 6, "#ffffff", 'text-anchor="middle"')}`;
  // ATmega2560 (100-pin square chip, set at 45°).
  let legs = "";
  for (let i = 0; i < 25; i++) {
    const o = 2.6 + i * 1.8;
    legs += `<rect x="${226 + o}" y="107.5" width="0.9" height="3" fill="#c9cdd1"/><rect x="${226 + o}" y="157.5" width="0.9" height="3" fill="#c9cdd1"/>`;
    legs += `<rect x="223.5" y="${110 + o}" width="3" height="0.9" fill="#c9cdd1"/><rect x="273.5" y="${110 + o}" width="3" height="0.9" fill="#c9cdd1"/>`;
  }
  s += `<g transform="rotate(45 250 134)">${legs}<rect x="226" y="110" width="48" height="48" fill="url(#g-black)"/><circle cx="231" cy="115" r="1.4" fill="#2c2c2c"/></g>
    ${smd(130, 120, 6, 3)}${smd(130, 128, 6, 3)}${smd(196, 98, 6, 3)}${smd(290, 98, 6, 3)}${smd(140, 96, 6, 3)}${smd(48, 110, 6, 3)}`;
  // Header strips and their printed labels.
  s += `<rect x="70" y="4" width="104" height="12" fill="#1d1d1d"/><rect x="176" y="4" width="84" height="12" fill="#1d1d1d"/><rect x="266" y="4" width="84" height="12" fill="#1d1d1d"/>
    <rect x="108" y="194" width="84" height="12" fill="#1d1d1d"/><rect x="196" y="194" width="84" height="12" fill="#1d1d1d"/><rect x="286" y="194" width="84" height="12" fill="#1d1d1d"/>
    <rect x="374" y="19" width="22" height="182" fill="#1d1d1d"/>`;
  s += socket(114, 200);
  for (const p of def.pins) {
    s += socket(p.x, p.y);
    if (p.x > 372) continue;
    const top = p.y < 105;
    s += vlabel(p.x, top ? p.y + 8 : p.y - 8, megaLabel(p.name), 4.4, "#ffffff", top ? "end" : "start");
  }
  // Double header: even pins on the inner row (labels to the left), odd pins outside (labels to the right).
  for (let k = 0; k < 16; k++) {
    const y = 35 + k * 10 + 1.6;
    s += text(371, y, String(22 + 2 * k), 4.2, "#ffffff", 'text-anchor="end"');
    s += text(395.4, y - 0.2, String(23 + 2 * k), 3.6, "#ffffff");
  }
  s += text(385, 15.5, "5V", 4.4, "#ffffff", 'text-anchor="middle"') + text(385, 208.5, "GND", 4.4, "#ffffff", 'text-anchor="middle"');
  s += `<path d="M118 41H262" stroke="#ffffff" stroke-width="0.8"/>${text(190, 39.5, "PWM", 4.6, "#ffffff", 'text-anchor="middle"')}
    <path d="M268 41H350" stroke="#ffffff" stroke-width="0.8"/>${text(309, 39.5, "COMMUNICATION", 4.6, "#ffffff", 'text-anchor="middle"')}
    <path d="M120 174H190M200 174H352" stroke="#ffffff" stroke-width="0.8"/>${text(156, 172, "POWER", 4.6, "#ffffff", 'text-anchor="middle"')}${text(282, 172, "ANALOG IN", 4.6, "#ffffff", 'text-anchor="middle"')}`;
  return s;
}

/** Header pads with labels written towards the middle of the board. */
function boardHeaders(def: PartDef, labelColor: string, rename: Record<string, string> = {}): string {
  let s = "";
  const mid = def.height / 2;
  for (const p of def.pins) {
    s += pad(p);
    const top = p.y < mid;
    const label = rename[p.name] ?? p.name.replace(/\.\d+$/, "");
    s += vlabel(p.x, top ? p.y + 6 : p.y - 6, label, 4.6, labelColor, top ? "end" : "start");
  }
  return s;
}

function nano(def: PartDef): string {
  return `<rect x="0" y="0" width="180" height="80" rx="3" fill="#1d5fc2"/><rect x="0" y="0" width="180" height="80" rx="3" fill="url(#g-shade-v)" opacity="0.35"/>
    <rect x="-6" y="29" width="22" height="22" rx="2" fill="url(#g-silver)" stroke="#8a9096" stroke-width="0.6"/>
    <rect x="70" y="28" width="26" height="26" rx="1" fill="url(#g-black)" transform="rotate(45 83 41)"/>
    <rect x="124" y="33" width="14" height="14" rx="2" fill="url(#g-silver)"/><circle cx="131" cy="40" r="3.5" fill="#d9dde0"/>
    ${text(150, 44, "NANO", 7, "#ffffff", 'font-weight="600"')}${boardHeaders(def, "#ffffff", { D0: "RX0/D0", D1: "TX1/D1" })}`;
}

function espBoard(def: PartDef, label: string, pcb: string): string {
  return `<rect x="0" y="0" width="200" height="110" rx="3" fill="${pcb}"/><rect x="0" y="0" width="200" height="110" rx="3" fill="url(#g-shade-v)" opacity="0.25"/>
    <rect x="-6" y="44" width="20" height="22" rx="2" fill="url(#g-silver)" stroke="#8a9096" stroke-width="0.6"/>
    <rect x="140" y="38" width="56" height="34" rx="2" fill="url(#g-silver)" stroke="#9a9ea3" stroke-width="0.6"/>
    <path d="M191 41h3v28h-3" stroke="#b08d2e" stroke-width="1.6" fill="none"/>
    ${text(165, 58, label, 8, "#555555", 'text-anchor="middle" font-weight="700"')}
    <rect x="30" y="38" width="12" height="9" rx="1" fill="url(#g-silver)"/><rect x="30" y="63" width="12" height="9" rx="1" fill="url(#g-silver)"/>
    <rect x="18.5" y="27" width="7" height="5" rx="1" fill="#c9d3e6" opacity="0.75"/>
    ${text(48, 45, "EN", 4.6, "#dddddd")}${text(48, 70, "BOOT", 4.6, "#dddddd")}${boardHeaders(def, "#e8e8e8")}`;
}

/** NodeMCU seen from the component side: USB on the left, ESP-12 module and antenna on the right (D0 and A0 end). */
function nodemcu(def: PartDef): string {
  return `<rect x="0" y="0" width="200" height="110" rx="3" fill="#2a2b2d"/><rect x="0" y="0" width="200" height="110" rx="3" fill="url(#g-shade-v)" opacity="0.25"/>
    <rect x="-6" y="44" width="20" height="22" rx="2" fill="url(#g-silver)" stroke="#8a9096" stroke-width="0.6"/>
    <rect x="140" y="38" width="56" height="34" rx="2" fill="url(#g-silver)" stroke="#9a9ea3" stroke-width="0.6"/>
    <path d="M191 41h3v28h-3" stroke="#b08d2e" stroke-width="1.6" fill="none"/>
    ${text(165, 58, "ESP8266", 8, "#555555", 'text-anchor="middle" font-weight="700"')}
    <rect x="30" y="38" width="12" height="9" rx="1" fill="url(#g-silver)"/><rect x="30" y="63" width="12" height="9" rx="1" fill="url(#g-silver)"/>
    <rect x="131" y="40" width="7" height="5" rx="1" fill="#c9d3e6" opacity="0.75"/>
    ${text(48, 45, "RST", 4.6, "#dddddd")}${text(48, 70, "FLASH", 4.6, "#dddddd")}${boardHeaders(def, "#e8e8e8")}`;
}

function pico(def: PartDef): string {
  return `<rect x="0" y="0" width="220" height="90" rx="3" fill="#2a8a49"/><rect x="0" y="0" width="220" height="90" rx="3" fill="url(#g-shade-v)" opacity="0.3"/>
    <rect x="-6" y="35" width="20" height="20" rx="2" fill="url(#g-silver)" stroke="#8a9096" stroke-width="0.6"/>
    <rect x="118" y="33" width="26" height="26" rx="1" fill="url(#g-black)"/>${text(131, 48, "RP2040", 4.6, "#aaaaaa", 'text-anchor="middle" font-family="Consolas, monospace"')}
    <rect x="160" y="32" width="40" height="28" rx="2" fill="url(#g-silver)" stroke="#9a9ea3" stroke-width="0.6"/>
    ${text(180, 50, "W", 8, "#555555", 'text-anchor="middle" font-weight="700"')}
    <rect x="92" y="36" width="12" height="12" rx="2" fill="#f0f0f0"/>${text(98, 55, "BOOTSEL", 4.2, "#ffffff", 'text-anchor="middle"')}
    <rect x="19" y="38" width="8" height="5" rx="1" fill="#e9e4d4" stroke="#b9b29c" stroke-width="0.4"/>${text(23, 50, "LED", 4.2, "#ffffff", 'text-anchor="middle"')}${boardHeaders(def, "#ffffff")}`;
}

// ---------- Bendable legs ----------

/** Where a bendable leg leaves the body, and its normal shape: bend points then the end. */
interface LegDef {
  base: Point;
  points: Point[];
}

const p = (x: number, y: number): Point => ({ x, y });

/** The legs of an LED leave it side by side. The short one (−) goes straight
 *  down; the long one (+) is folded outwards, so that it is easy to tell. */
const LED_LEGS: Record<string, LegDef> = {
  A: { base: p(9.8, 19), points: [p(9.8, 24.2), p(5, 29), p(5, 40)] },
  K: { base: p(15, 19), points: [p(15, 40)] },
};

/** Parts whose legs can be stretched and bent (hold Alt and drag). */
export const LEGS: Record<string, Record<string, LegDef>> = {
  resistor: { "1": { base: p(7.5, 5), points: [p(0, 5)] }, "2": { base: p(32.5, 5), points: [p(40, 5)] } },
  diode: { A: { base: p(9.5, 5), points: [p(0, 5)] }, K: { base: p(30.5, 5), points: [p(40, 5)] } },
  led: LED_LEGS,
  "rgb-led-2pin": LED_LEGS,
  capacitor: { "+": { base: p(5, 20), points: [p(5, 30)] }, "-": { base: p(15, 20), points: [p(15, 30)] } },
  ldr: { "1": { base: p(6.4, 16), points: [p(6.4, 21), p(5, 23.4), p(5, 30)] }, "2": { base: p(13.6, 16), points: [p(13.6, 21), p(15, 23.4), p(15, 30)] } },
  thermistor: { "1": { base: p(7, 16), points: [p(7, 20.6), p(5, 23.4), p(5, 30)] }, "2": { base: p(13, 16), points: [p(13, 20.6), p(15, 23.4), p(15, 30)] } },
};

/** All points of a leg, from the body to the end. */
export function legPoints(kind: string, pin: string, legs?: Record<string, Point[]>): Point[] {
  const d = LEGS[kind]?.[pin];
  if (!d) return [];
  const custom = legs?.[pin];
  return [d.base, ...(custom && custom.length ? custom : d.points)];
}

const LEG_TIP = 3;

/** The last bit of a leg, which goes into the hole. */
export function legTip(kind: string, pin: string, legs?: Record<string, Point[]>): string {
  const pts = legPoints(kind, pin, legs);
  const end = pts[pts.length - 1];
  const prev = pts[pts.length - 2];
  if (!end || !prev) return "";
  const len = Math.hypot(end.x - prev.x, end.y - prev.y) || 1;
  const t = Math.min(LEG_TIP, len) / len;
  return `M${end.x - (end.x - prev.x) * t} ${end.y - (end.y - prev.y) * t}L${end.x} ${end.y}`;
}

/** Grey metal legs, drawn along their points. */
function drawLegs(def: PartDef, legs?: Record<string, Point[]>): string {
  let s = "";
  for (const pin of Object.keys(LEGS[def.kind] ?? {})) {
    const pts = legPoints(def.kind, pin, legs);
    if (pts.length < 2) continue;
    const d = pts.map((q, i) => `${i ? "L" : "M"}${q.x} ${q.y}`).join(" ");
    s += `<path d="${d}" fill="none" stroke="${METAL}" stroke-width="3" stroke-linejoin="round" stroke-linecap="round"/>`;
    s += `<path d="${d}" fill="none" stroke="${METAL_LIGHT}" stroke-width="0.9" stroke-linejoin="round" transform="translate(-0.7 -0.5)"/>`;
  }
  return s;
}

/** Returns the drawing for a part. `props` holds settings such as colour;
 *  `legs` holds stretched or bent legs. */
export function drawPart(def: PartDef, props: Record<string, string>, legs?: Record<string, Point[]>): string {
  return drawLegs(def, legs) + drawBody(def, props);
}

function drawBody(def: PartDef, props: Record<string, string>): string {
  switch (def.kind) {
    case "arduino-uno":
      return uno(def, false);
    case "arduino-uno-smd":
      return uno(def, true);
    case "arduino-mega":
      return mega(def);
    case "arduino-nano":
      return nano(def);
    case "esp32-devkit":
      return espBoard(def, "ESP32", "#1f2022");
    case "esp8266-nodemcu":
      return nodemcu(def);
    case "pico-w":
      return pico(def);
    case "battery-9v":
      return battery(props);
    case "cell-aa":
    case "cell-18650":
      return cellHolder(def.kind);
    case "power-bank-5v":
      return powerBank();
    case "dc-supply":
      return dcSupply(props);
    case "resistor":
      return resistor(props);
    case "potentiometer":
      return potentiometer(props);
    case "capacitor":
      return capacitor();
    case "diode":
      return diode();
    case "push-button":
      return pushButton();
    case "push-button-2pin":
      return pushButton2();
    case "slide-switch":
      return slideSwitch(props);
    case "switch-spst":
    case "switch-spdt":
    case "switch-dpdt":
      return toggleSwitch(def.kind, props);
    case "ldr":
      return ldr();
    case "led":
      return led(props);
    case "rgb-led":
      return rgbLed();
    case "rgb-led-2pin":
      return rgbLed2();
    case "seven-segment":
    case "seven-segment-ca":
      return sevenSegment(def.kind === "seven-segment-ca");
    case "lcd-i2c":
      return lcd(def, props) + lcdText(props);
    case "oled-ssd1306":
      return oled(def);
    case "hc-sr04":
      return hcsr04();
    case "dht11":
      return dht11();
    case "pir":
      return pir();
    case "ir-sensor":
      return irSensor();
    case "buzzer":
      return buzzer();
    case "servo":
      return servo();
    case "dc-motor":
      return dcMotor();
    case "relay":
      return relay();
    case "npn":
      return transistor("NPN");
    case "pnp":
      return transistor("PNP");
    case "thermistor":
      return thermistor();
    case "74hc595":
      return dipChip(def, "");
    case "at89c51":
    case "at89c52":
    case "at89s51":
    case "at89s52":
      return dip40(def);
    case "atmega8":
      return dipChip(def, "");
    case "atmega16":
    case "atmega32":
      return dipChip(def, `AVR · ${def.kind === "atmega16" ? 16 : 32} KB`);
    case "atmega128":
      return avrAdapter(def);
    case "crystal":
      return crystal(props);
    case "crystal-caps":
      return crystalCaps(props);
    case "dev-8051":
    case "dev-atmega8":
    case "dev-atmega16":
    case "dev-atmega128":
      return devBoard(def, props);
    case "capacitor-ceramic":
      return ceramicCap(props);
    case "lcd-16x2":
      return lcdParallel(def);
    default:
      return `<rect x="0" y="0" width="${def.width}" height="${def.height}" rx="3" fill="#cccccc"/>`;
  }
}

/** Small picture for the palette, drawn from the full part scaled to fit. */
// ---------- Simulation effects ----------

/** Live state of a part from the simulator (mirrors the Rust PartState). */
export interface LiveState {
  current: number;
  voltage: number;
  level: number;
  channels: number[];
  on: boolean;
  burnt: boolean;
  hot: boolean;
  direction: number;
  /** What an I2C display shows while a program drives it. */
  screen?: Screen;
}


/** The LCD's dot-matrix characters, drawn over a fresh screen. */
function lcdScreen(sc: Screen): string {
  const bg = sc.light ? "#4d86ff" : "#22356e";
  let s = `<g class="readable"><rect x="50" y="34" width="242" height="72" rx="2" fill="${bg}"/>`;
  if (sc.light) s += `<rect x="50" y="34" width="242" height="72" rx="2" fill="#bcd6ff" opacity="0.18"/>`;
  if (sc.contrast > 0) {
    const cells = sc.cells ?? [];
    const cg = sc.cgram ?? [];
    let d = "";
    for (let i = 0; i < 32; i++) {
      const x0 = 63.3 + (i % 16) * 13.6;
      const y0 = 45 + Math.floor(i / 16) * 24;
      lcdGlyph(cells[i] ?? 32, cg).forEach((row, r) => {
        for (let c = 0; c < 5; c++) {
          if (row & (16 >> c)) d += `M${(x0 + c * 2.28).toFixed(2)} ${(y0 + r * 2.375).toFixed(2)}h2v2.1h-2z`;
        }
      });
    }
    // The parallel LCD's contrast (V0) fades the text; the I2C module is set at the factory.
    const k = sc.contrast / 255;
    s += `<path d="${d}" fill="#f2f6ff" opacity="${((sc.light ? 1 : 0.45) * k).toFixed(2)}"/>`;
    if (sc.cursor !== undefined) {
      const x0 = 63.3 + (sc.cursor % 16) * 13.6;
      const y0 = 45 + Math.floor(sc.cursor / 16) * 24;
      s += `<rect x="${x0}" y="${y0 + 7 * 2.375}" width="11.4" height="2.1" fill="#f2f6ff"/>`;
      s += `<rect class="lcd-blink" x="${x0}" y="${y0}" width="11.4" height="19" fill="#f2f6ff" opacity="0.8"/>`;
    }
  }
  return s + `<rect x="50" y="34" width="242" height="72" rx="2" fill="url(#g-shade-v)" opacity="0.35"/></g>`;
}

/** The OLED's 128 x 64 pixels, as runs of lit pixels in one path. */
function oledScreen(sc: Screen): string {
  let bytes: string;
  try {
    bytes = atob(sc.pixels ?? "");
  } catch {
    return "";
  }
  const px = 46 / 128;
  const top = 20 + (28 - 64 * px) / 2;
  let d = "";
  for (let y = 0; y < 64; y++) {
    let x = 0;
    while (x < 128) {
      const on = (b: number): boolean => ((bytes.charCodeAt(y * 16 + (b >> 3)) || 0) & (0x80 >> (b & 7))) !== 0;
      if (!on(x)) {
        x++;
        continue;
      }
      const start = x;
      while (x < 128 && on(x)) x++;
      d += `M${(7 + start * px).toFixed(3)} ${(top + y * px).toFixed(3)}h${((x - start) * px).toFixed(3)}v${(px + 0.02).toFixed(3)}h-${((x - start) * px).toFixed(3)}z`;
    }
  }
  if (!d) return "";
  // Rows overlap a little so no hairline gaps show between them.
  return `<g class="readable"><rect x="7" y="20" width="46" height="28" fill="none"/><path d="${d}" fill="#eaf4ff" opacity="${(0.55 + (0.45 * sc.contrast) / 255).toFixed(2)}"/></g>`;
}

/** Flashing sparks round a part that has just burnt out. */
const sparks = (x: number, y: number, r: number): string => {
  let rays = "";
  for (let i = 0; i < 10; i++) {
    const a = (i * Math.PI) / 5 + (i % 2) * 0.25;
    const r1 = r * (i % 2 ? 0.85 : 0.95);
    const r2 = r * (i % 2 ? 1.3 : 1.7);
    rays += `<line x1="${(x + Math.cos(a) * r1).toFixed(2)}" y1="${(y + Math.sin(a) * r1).toFixed(2)}" x2="${(x + Math.cos(a) * r2).toFixed(2)}" y2="${(y + Math.sin(a) * r2).toFixed(2)}"/>`;
  }
  const dots = [0.6, 1.9, 3.3, 4.6]
    .map((a) => `<circle cx="${(x + Math.cos(a) * r * 1.3).toFixed(2)}" cy="${(y + Math.sin(a) * r * 1.3).toFixed(2)}" r="0.9"/>`)
    .join("");
  return `<g class="sparks"><circle cx="${x}" cy="${y}" r="${r * 0.9}" fill="#ffb020" opacity="0.35" filter="url(#f-glow)"/><g class="spark-rays spark-under">${rays}</g><g class="spark-rays">${rays}</g><g class="spark-dots">${dots}</g></g>`;
};

const smoke = (x: number, y: number): string =>
  `<g class="smoke" transform="translate(${x} ${y})"><circle cx="0" cy="0" r="4" /><circle cx="3" cy="-5" r="3.2" /><circle cx="-2" cy="-10" r="3.6" /></g>`;

/** A soft halo of light. */
const glow = (x: number, y: number, r: number, color: string, level: number): string =>
  `<circle cx="${x}" cy="${y}" r="${r}" fill="${color}" opacity="${(0.25 + 0.6 * level).toFixed(2)}" filter="url(#f-glow)" class="sim-fx"/>`;

/** Extra drawing on top of a part while the simulation runs. */
export function drawLive(def: PartDef, props: Record<string, string>, st: LiveState | undefined, pressed: boolean): string {
  let s = "";
  if (pressed && def.kind === "push-button") s += `<circle cx="20" cy="25" r="8.2" fill="#000" opacity="0.45"/>`;
  if (pressed && def.kind === "push-button-2pin") s += `<circle cx="15" cy="25" r="6.6" fill="#000" opacity="0.45"/>`;
  if (!st) return s;
  switch (def.kind) {
    case "led": {
      if (st.burnt) {
        s += raised(`<path d="${LED_DOME}" fill="#2a2420" opacity="0.75"/>${sparks(10, 14, 11)}${smoke(10, 4)}`);
      } else if (st.level > 0) {
        const c = LED_COLORS[props.color ?? "red"] ?? "#e8262b";
        s += raised(`${glow(10, 13, 9 + 9 * st.level, c, st.level)}<path d="${LED_DOME}" fill="#ffffff" opacity="${(0.15 + 0.5 * st.level).toFixed(2)}"/>`);
      }
      break;
    }
    case "rgb-led": {
      const [r = 0, g = 0, b = 0] = st.channels;
      if (st.burnt) s += sparks(20, 15, 14) + smoke(20, 4);
      else if (r + g + b > 0) {
        const m = Math.max(r, g, b);
        const color = `rgb(${Math.round((255 * r) / m)},${Math.round((255 * g) / m)},${Math.round((255 * b) / m)})`;
        s += glow(20, 13, 10 + 8 * m, color, m) + `<path d="${dome(20)}" fill="${color}" opacity="${(0.3 + 0.5 * m).toFixed(2)}"/>`;
      }
      break;
    }
    case "rgb-led-2pin":
      if (st.burnt) s += raised(sparks(10, 14, 11) + smoke(10, 4));
      else if (st.level > 0)
        s += raised(`<g class="rgb-cycle"><circle cx="10" cy="13" r="${(9 + 9 * st.level).toFixed(1)}" opacity="${(0.25 + 0.6 * st.level).toFixed(2)}" filter="url(#f-glow)" class="sim-fx"/><path d="${LED_DOME}" opacity="${(0.35 + 0.45 * st.level).toFixed(2)}"/></g>`);
      break;
    case "seven-segment":
    case "seven-segment-ca": {
      // The glow goes on a group with a full-size invisible box: a filter on a
      // single flat (horizontal) line would have no area and not show at all.
      let lit = "";
      st.channels.slice(0, 7).forEach((l, i) => {
        if (l > 0) lit += `<path d="${SEGMENTS[i] ?? ""}" stroke="#ff3b2f" stroke-width="3.8" stroke-linecap="round" opacity="${(0.45 + 0.55 * l).toFixed(2)}"/>`;
      });
      if (lit) lit = `<g filter="url(#f-glow-sm)">${SEG_BOX}${lit}</g>${lit}`;
      if ((st.channels[7] ?? 0) > 0) lit += `<circle cx="${SEG_DP.x}" cy="${SEG_DP.y}" r="2.3" fill="#ff3b2f" filter="url(#f-glow-sm)"/>`;
      if (lit) s += `<g class="readable">${SEG_BOX}${lit}</g>`;
      if (st.burnt) s += smoke(30, 10);
      break;
    }
    case "lcd-i2c":
    case "lcd-16x2":
      if (st.burnt) s += `<rect x="50" y="34" width="242" height="72" fill="#0b1020" opacity="0.8"/>${smoke(160, 30)}`;
      else if (st.on && st.screen) s += lcdScreen(st.screen);
      else if (st.on) s += `<rect x="50" y="34" width="242" height="72" rx="2" fill="#9cc4ff" opacity="0.28"/>`;
      else s += `<rect x="50" y="34" width="242" height="72" rx="2" fill="#0d1a3a" opacity="0.6"/>`;
      break;
    case "oled-ssd1306":
      if (st.burnt) s += smoke(30, 20);
      else if (st.on && st.screen?.light) s += oledScreen(st.screen);
      break;
    case "buzzer":
      if (st.on) {
        s += `<g class="sound-waves" stroke="#2f7de1" stroke-width="1.4" fill="none" stroke-linecap="round">
          <path d="M31 18a10 10 0 0 1 0 14"/><path d="M35 14a16 16 0 0 1 0 22"/><path d="M-1 18a10 10 0 0 0 0 14"/><path d="M-5 14a16 16 0 0 0 0 22"/></g>`;
      }
      break;
    case "dc-motor":
      if (st.on) {
        // Turns faster as the voltage rises (level 1 = rated 6 V, about 9000 rpm).
        const secs = Math.max(0.05, 0.4 / Math.max(0.05, st.level)).toFixed(3);
        const rpm = Math.round((st.level * 9000) / 10) * 10;
        s += `<text x="35" y="-4" font-size="6.5" text-anchor="middle" fill="${st.hot ? "#d4380d" : "#333333"}" ${FONT}>${rpm} rpm</text>`;
        s += `<g class="motor-spin ${st.direction < 0 ? "reverse" : ""}" style="animation-duration:${secs}s">${FAN}</g>`;
      }
      break;
    case "resistor":
    case "potentiometer":
      if (st.hot) s += `<rect x="6" y="-3" width="28" height="16" rx="8" fill="#ff6a00" opacity="${(0.3 + 0.5 * st.level).toFixed(2)}" filter="url(#f-glow)" class="sim-fx"/>${st.level > 0.5 ? smoke(20, -4) : ""}`;
      break;
    case "battery-9v":
      if (st.hot) s += `<rect x="4" y="10" width="52" height="78" rx="4" fill="#ff3b1f" opacity="0.35" filter="url(#f-glow)" class="sim-fx"/>${smoke(30, 4)}`;
      break;
    case "cell-aa":
    case "cell-18650":
      if (st.hot) s += `<rect x="9" y="8" width="70" height="18" rx="3" fill="#ff3b1f" opacity="0.4" filter="url(#f-glow)" class="sim-fx"/>${smoke(45, 4)}`;
      break;
    case "power-bank-5v":
      if (st.hot) s += `<rect x="0" y="6" width="80" height="44" rx="6" fill="#ff3b1f" opacity="0.3" filter="url(#f-glow)" class="sim-fx"/>${smoke(40, 4)}`;
      break;
    case "dc-supply": {
      // While running, the display shows what the supply is giving, and CV or CC lights.
      const cc = st.level > 0;
      const v = Math.max(0, st.voltage);
      const a = Math.max(0, st.current);
      s += `<rect x="7" y="15" width="96" height="24" fill="#10261a"/>
        <text x="55" y="26" font-size="9" text-anchor="end" fill="#5dff8a" font-family="Consolas, monospace">${v.toFixed(v < 10 ? 2 : 1)} V</text>
        <text x="100" y="26" font-size="9" text-anchor="end" fill="${cc ? "#ffb84d" : "#5dff8a"}" font-family="Consolas, monospace">${a.toFixed(a < 10 ? 3 : 2)} A</text>
        <text x="55" y="36" font-size="4.6" text-anchor="end" fill="#7fbf8f" ${FONT}>OUTPUT</text><text x="100" y="36" font-size="4.6" text-anchor="end" fill="#7fbf8f" ${FONT}>${cc ? "CURRENT LIMIT" : "OUTPUT"}</text>
        <circle cx="86" cy="${cc ? 62 : 52}" r="2.2" fill="${cc ? "#ff4b3a" : "#5dff6e"}" filter="url(#f-glow-sm)"/>`;
      break;
    }
    case "servo": {
      const deg = (st.channels[0] ?? 0.5) * 180;
      // The angle stands below the arm, which only turns through the upper half.
      s += `<rect x="42" y="33" width="28" height="10" fill="#f3f4f5"/><text x="56" y="42" class="servo-angle" font-size="8.8" font-weight="700" text-anchor="middle" fill="#1d4f9c" ${FONT}>${Math.round(deg)}°</text>${servoArm(deg)}`;
      break;
    }
    case "dht11":
      if (st.on)
        s += `<rect x="-6" y="-13" width="52" height="10" rx="2" fill="#1f2a3a" opacity="0.85"/><text x="20" y="-5.6" font-size="6.2" text-anchor="middle" fill="#ffffff" ${FONT}>${esc(props.temp ?? "25")} °C · ${esc(props.humidity ?? "60")} %</text>`;
      break;
    case "pir":
      if (props.motion === "1") s += `<circle cx="30" cy="22" r="4" fill="#ff3b2f" opacity="0.8" filter="url(#f-glow-sm)"/>`;
      break;
    case "ir-sensor":
      if (st.level > 0) s += `<rect x="44" y="5" width="5" height="3.2" rx="0.6" fill="#ff3b2f" filter="url(#f-glow-sm)"/>`;
      if (st.on) s += `<rect x="44" y="12" width="5" height="3.2" rx="0.6" fill="#3cff6a" filter="url(#f-glow-sm)"/>`;
      break;
    case "relay":
      if (st.level > 0) s += `<rect x="47" y="53" width="6" height="3.6" rx="0.7" fill="${st.on ? "#ff3b2f" : "#3cff6a"}" filter="url(#f-glow-sm)"/>`;
      if (st.on) s += `<rect x="19" y="36.4" width="22" height="7.6" rx="3.8" fill="#ffffff"/><text x="30" y="42" font-size="5.4" font-weight="700" text-anchor="middle" fill="#c4261b" ${FONT}>ON</text>`;
      break;
    case "arduino-uno":
    case "arduino-uno-smd":
      s += `<rect x="232" y="64" width="7" height="4" rx="0.6" fill="#7dff8a" filter="url(#f-glow-sm)"/>`;
      // L (pin 13) and TX lights while a program runs.
      if ((st.channels[0] ?? 0) > 0)
        s += `<rect x="113" y="43" width="9" height="6" rx="1" fill="#ffb21f" opacity="${(0.4 + 0.6 * (st.channels[0] ?? 0)).toFixed(2)}" filter="url(#f-glow-sm)"/>`;
      if ((st.channels[1] ?? 0) > 0) s += `<rect x="113" y="61" width="9" height="6" rx="1" fill="#ffb21f" filter="url(#f-glow-sm)"/>`;
      if (st.hot) s += smoke(240, 180);
      break;
    case "arduino-mega":
      s += `<rect x="232" y="64" width="7" height="4" rx="0.6" fill="#7dff8a" filter="url(#f-glow-sm)"/>`;
      // L (pin 13) and TX light while a program runs.
      if ((st.channels[0] ?? 0) > 0)
        s += `<rect x="113" y="43" width="9" height="6" rx="1" fill="#ffb21f" opacity="${(0.4 + 0.6 * (st.channels[0] ?? 0)).toFixed(2)}" filter="url(#f-glow-sm)"/>`;
      if ((st.channels[1] ?? 0) > 0) s += `<rect x="113" y="61" width="9" height="6" rx="1" fill="#ffb21f" filter="url(#f-glow-sm)"/>`;
      if (st.hot) s += smoke(250, 134);
      break;
    case "arduino-nano":
      s += `<circle cx="150" cy="56" r="2" fill="#7dff8a" filter="url(#f-glow-sm)"/>`;
      if ((st.channels[0] ?? 0) > 0)
        s += `<circle cx="150" cy="25" r="2.2" fill="#ffb21f" opacity="${(0.4 + 0.6 * (st.channels[0] ?? 0)).toFixed(2)}" filter="url(#f-glow-sm)"/>`;
      break;
    case "esp32-devkit":
      s += `<circle cx="22" cy="80" r="2" fill="#ff4b3a" filter="url(#f-glow-sm)"/>`;
      // The blue on-board LED (GPIO 2) while a program runs.
      if ((st.channels[0] ?? 0) > 0)
        s += `<rect x="18.5" y="27" width="7" height="5" rx="1" fill="#3d8bff" opacity="${(0.4 + 0.6 * (st.channels[0] ?? 0)).toFixed(2)}" filter="url(#f-glow-sm)"/>`;
      break;
    case "esp8266-nodemcu":
      // The blue LED on the ESP-12 module (GPIO 2, D4) while a program runs.
      if ((st.channels[0] ?? 0) > 0)
        s += `<rect x="131" y="40" width="7" height="5" rx="1" fill="#3d8bff" opacity="${(0.4 + 0.6 * (st.channels[0] ?? 0)).toFixed(2)}" filter="url(#f-glow-sm)"/>`;
      break;
    case "pico-w":
      // The on-board LED, Pin("LED"), while a program runs.
      if ((st.channels[0] ?? 0) > 0)
        s += `<rect x="19" y="38" width="8" height="5" rx="1" fill="#5dff6e" opacity="${(0.4 + 0.6 * (st.channels[0] ?? 0)).toFixed(2)}" filter="url(#f-glow-sm)"/>`;
      break;
    default:
      if (st.burnt) s += smoke(def.width / 2, 0);
  }
  return s;
}
