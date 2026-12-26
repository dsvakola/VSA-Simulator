// The metal legs of components: how they leave the body, how they are drawn,
// and how they are made longer, shorter or bent. All places are in the part's
// own coordinates (10 = 0.1 inch) unless said otherwise.
import type { PartDef, PlacedPart } from "../api";
import { toWorldPoint, type Point } from "../geometry";

export const METAL = "#8c8c8c";
export const METAL_LIGHT = "#adadad";

/** Where a bendable leg leaves the body, and its normal shape: bend points then the end. */
interface LegDef {
  base: Point;
  points: Point[];
}

export type Legs = Record<string, Point[]>;

const p = (x: number, y: number): Point => ({ x, y });

/** The legs of an LED leave it side by side. The short one (−) goes straight
 *  down; the long one (+) is folded outwards, so that it is easy to tell. */
const LED_LEGS: Record<string, LegDef> = {
  A: { base: p(9.8, 19), points: [p(9.8, 24.2), p(5, 29), p(5, 40)] },
  K: { base: p(15, 19), points: [p(15, 24.2), p(15, 40)] },
};

/** The outer legs of a transistor are bent outwards, to 0.1 inch steps. */
const TRANSISTOR_LEGS: Record<string, LegDef> = {
  E: { base: p(10, 19), points: [p(10, 22.6), p(5, 26.4), p(5, 30)] },
  B: { base: p(15, 19), points: [p(15, 22.6), p(15, 30)] },
  C: { base: p(20, 19), points: [p(20, 22.6), p(25, 26.4), p(25, 30)] },
};

/** Parts whose legs can be made longer or shorter and be bent. A leg keeps its
 *  knee near the body when its end is pulled away, like the wire of a real one. */
export const LEGS: Record<string, Record<string, LegDef>> = {
  resistor: { "1": { base: p(7.5, 5), points: [p(5.2, 5), p(0, 5)] }, "2": { base: p(32.5, 5), points: [p(34.8, 5), p(40, 5)] } },
  diode: { A: { base: p(9.5, 5), points: [p(5.2, 5), p(0, 5)] }, K: { base: p(30.5, 5), points: [p(34.8, 5), p(40, 5)] } },
  led: LED_LEGS,
  "rgb-led-2pin": LED_LEGS,
  "rgb-led": {
    R: { base: p(13.4, 19), points: [p(13.4, 23.4), p(5, 29.6), p(5, 40)] },
    K: { base: p(17.8, 19), points: [p(17.8, 23.4), p(15, 29.6), p(15, 40)] },
    G: { base: p(22.2, 19), points: [p(22.2, 23.4), p(25, 29.6), p(25, 40)] },
    B: { base: p(26.6, 19), points: [p(26.6, 23.4), p(35, 29.6), p(35, 40)] },
  },
  npn: TRANSISTOR_LEGS,
  pnp: TRANSISTOR_LEGS,
  capacitor: { "+": { base: p(5, 20), points: [p(5, 24), p(5, 30)] }, "-": { base: p(15, 20), points: [p(15, 24), p(15, 30)] } },
  "capacitor-ceramic": { "1": { base: p(7.6, 14), points: [p(5, 9.4), p(5, 0)] }, "2": { base: p(12.4, 14), points: [p(15, 9.4), p(15, 0)] } },
  crystal: { "1": { base: p(10, 12), points: [p(10, 5), p(10, 0)] }, "2": { base: p(20, 12), points: [p(20, 5), p(20, 0)] } },
  ldr: { "1": { base: p(6.4, 16), points: [p(6.4, 21), p(5, 23.4), p(5, 30)] }, "2": { base: p(13.6, 16), points: [p(13.6, 21), p(15, 23.4), p(15, 30)] } },
  thermistor: { "1": { base: p(7, 16), points: [p(7, 20.6), p(5, 23.4), p(5, 30)] }, "2": { base: p(13, 16), points: [p(13, 20.6), p(15, 23.4), p(15, 30)] } },
};

/** All points of a leg, from the body to the end. */
export function legPoints(kind: string, pin: string, legs?: Legs): Point[] {
  const d = LEGS[kind]?.[pin];
  if (!d) return [];
  const custom = legs?.[pin];
  return [d.base, ...(custom && custom.length ? custom : d.points)];
}

// ---------- Drawing ----------

/** The colours on the legs of an RGB LED tell them apart. */
const SLEEVES: Record<string, Record<string, string>> = { "rgb-led": { R: "#e8262b", K: "#3a3a3a", G: "#22b14c", B: "#1f6fe0" } };

/** The place `d` before the end of a leg, on its last straight bit. */
function beforeEnd(pts: Point[], d: number): Point | null {
  const end = pts[pts.length - 1];
  const prev = pts[pts.length - 2];
  if (!end || !prev) return null;
  const t = d / (Math.hypot(end.x - prev.x, end.y - prev.y) || 1);
  return { x: end.x + (prev.x - end.x) * Math.min(t, 1), y: end.y + (prev.y - end.y) * Math.min(t, 1) };
}

const LEG_TIP = 3;

/** The last bit of a leg, which goes into the hole. */
export function legTip(kind: string, pin: string, legs?: Legs): string {
  const pts = legPoints(kind, pin, legs);
  const end = pts[pts.length - 1];
  const from = beforeEnd(pts, LEG_TIP);
  return end && from ? `M${from.x} ${from.y}L${end.x} ${end.y}` : "";
}

/** Where the handle of a leg stands: just past its end, clear of the hole. */
export function legGrip(kind: string, pin: string, legs?: Legs): Point | null {
  const pts = legPoints(kind, pin, legs);
  const end = pts[pts.length - 1];
  const prev = pts[pts.length - 2];
  if (!end || !prev) return null;
  const len = Math.hypot(end.x - prev.x, end.y - prev.y) || 1;
  return { x: end.x + ((end.x - prev.x) / len) * 5.4, y: end.y + ((end.y - prev.y) / len) * 5.4 };
}

/** Grey metal legs, drawn along their points. */
export function drawLegs(kind: string, legs?: Legs): string {
  let s = "";
  for (const pin of Object.keys(LEGS[kind] ?? {})) {
    const pts = legPoints(kind, pin, legs);
    if (pts.length < 2) continue;
    const d = pts.map((q, i) => `${i ? "L" : "M"}${q.x} ${q.y}`).join(" ");
    s += `<path d="${d}" fill="none" stroke="${METAL}" stroke-width="3" stroke-linejoin="round" stroke-linecap="round"/>`;
    s += `<path d="${d}" fill="none" stroke="${METAL_LIGHT}" stroke-width="0.9" stroke-linejoin="round" transform="translate(-0.7 -0.5)"/>`;
    const color = SLEEVES[kind]?.[pin];
    const a = beforeEnd(pts, 4.4);
    const b = beforeEnd(pts, 8);
    if (color && a && b) s += `<path d="M${a.x} ${a.y}L${b.x} ${b.y}" fill="none" stroke="${color}" stroke-width="4.2"/>`;
  }
  return s;
}

// ---------- Changing the length ----------

/** The way a leg goes when it leaves the body: down, up, left or right. */
function wayOf(d: LegDef): Point {
  const end = d.points[d.points.length - 1] ?? d.base;
  const dx = end.x - d.base.x;
  const dy = end.y - d.base.y;
  return Math.abs(dx) > Math.abs(dy) ? p(Math.sign(dx), 0) : p(0, Math.sign(dy));
}

/** The bends and the end of a leg whose end is pulled to `to`. The knees near
 *  the body stay; those that the end has come past are straightened out. */
export function legTo(kind: string, pin: string, points: Point[], to: Point): Point[] {
  const d = LEGS[kind]?.[pin];
  if (!d) return points;
  const way = wayOf(d);
  const along = (q: Point): number => q.x * way.x + q.y * way.y;
  const across = (q: Point): number => q.x * way.y - q.y * way.x;
  const knees = points.slice(0, -1).filter((k) => along(to) >= along(k) + 0.1 || Math.abs(across(to) - across(k)) > 6);
  return [...knees, to];
}

/** The longest leg, from the body to its end. */
const LONGEST = 130;

/** A part with all its legs longer by `by` (shorter if it is negative). Legs that
 *  stand side by side keep their ends in their holes, and the body moves away
 *  from them. A part with a leg at each side, such as a resistor, keeps its
 *  first end where it is and its body in the middle. Null when the legs cannot
 *  get longer or shorter. */
export function withLegs(part: PlacedPart, def: PartDef, by: number): Pick<PlacedPart, "x" | "y"> & { legs: Legs } | null {
  const all = Object.entries(LEGS[def.kind] ?? {});
  const last = all[all.length - 1];
  if (!last) return null;
  const lastWay = wayOf(last[1]);
  const apart = all.some(([, d]) => wayOf(d).x !== lastWay.x || wayOf(d).y !== lastWay.y);
  const step = apart ? by / 2 : by;
  const legs: Legs = {};
  for (const [pin, d] of all) {
    const way = wayOf(d);
    const points = legPoints(def.kind, pin, part.legs).slice(1);
    const end = points[points.length - 1] ?? d.base;
    const to = p(end.x + way.x * step, end.y + way.y * step);
    const length = (q: Point): number => (q.x - d.base.x) * way.x + (q.y - d.base.y) * way.y;
    const knee = d.points[0] ?? d.base;
    if (by < 0 ? length(to) < length(knee) : length(to) > LONGEST) return null;
    legs[pin] = legTo(def.kind, pin, points, to);
  }
  const o = toWorldPoint(part, def, 0, 0);
  const m = toWorldPoint(part, def, lastWay.x * step, lastWay.y * step);
  const sign = apart ? 1 : -1;
  const round = (v: number): number => Math.round(v * 1000) / 1000;
  return { x: round(part.x + sign * (m.x - o.x)), y: round(part.y + sign * (m.y - o.y)), legs };
}

/** True if every leg has its normal shape. */
export function legsAreNormal(kind: string, legs: Legs | undefined): boolean {
  return Object.entries(legs ?? {}).every(([pin, points]) => JSON.stringify(points) === JSON.stringify(LEGS[kind]?.[pin]?.points));
}
