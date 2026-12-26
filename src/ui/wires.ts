// Shapes and colours of jumper wires: the path through the bend points, the
// place on a wire nearest to the pointer, and the colour a new wire gets.
import { splitHole, type Endpoint } from "../api";
import type { Point } from "../geometry";

/** Jumper wire colours, in the order students know from breadboard kits. */
export const WIRE_COLORS: Array<[string, string]> = [
  ["Blue", "#1e6fd9"],
  ["Red", "#d62f2f"],
  ["Black", "#262626"],
  ["Yellow", "#f5c400"],
  ["Green", "#2ea84f"],
  ["Grey", "#8c8c8c"],
  ["White", "#f4f4f4"],
  ["Orange", "#f07c16"],
  ["Ochre", "#b8860b"],
  ["Cyan", "#18b8c9"],
  ["Brown", "#8b4513"],
  ["Purple", "#8e44ad"],
  ["Pink", "#e86fae"],
];
export const RED_WIRE = "#d62f2f";
export const BLACK_WIRE = "#262626";

/** The name of a wire colour, in small letters, for messages. */
export const colorName = (hex: string): string => (WIRE_COLORS.find(([, c]) => c === hex)?.[0] ?? "coloured").toLowerCase();

/** A darker shade of a colour, for the edge of a wire. */
export function darker(hex: string, k = 0.62): string {
  const m = /^#([0-9a-f]{6})$/i.exec(hex);
  if (!m) return "#333333";
  const n = parseInt(m[1] ?? "0", 16);
  const f = (v: number): string => Math.round(v * k).toString(16).padStart(2, "0");
  return `#${f((n >> 16) & 255)}${f((n >> 8) & 255)}${f(n & 255)}`;
}

/** Straight segments through the bend points, or a smooth curve through them. */
export function wirePath(pts: Point[], curved: boolean): string {
  const first = pts[0];
  if (!first) return "";
  if (!curved) return pts.map((p, i) => `${i ? "L" : "M"}${p.x} ${p.y}`).join(" ");
  if (pts.length === 2) {
    const b = pts[1] as Point;
    const len = Math.hypot(b.x - first.x, b.y - first.y);
    const sag = Math.min(18, len * 0.12);
    return `M${first.x} ${first.y} Q${(first.x + b.x) / 2} ${(first.y + b.y) / 2 + sag} ${b.x} ${b.y}`;
  }
  // Catmull-Rom spline through every point, drawn as cubic curves.
  let d = `M${first.x} ${first.y}`;
  for (let i = 0; i < pts.length - 1; i++) {
    const p0 = pts[i - 1] ?? (pts[i] as Point);
    const p1 = pts[i] as Point;
    const p2 = pts[i + 1] as Point;
    const p3 = pts[i + 2] ?? p2;
    const c1 = { x: p1.x + (p2.x - p0.x) / 6, y: p1.y + (p2.y - p0.y) / 6 };
    const c2 = { x: p2.x - (p3.x - p1.x) / 6, y: p2.y - (p3.y - p1.y) / 6 };
    d += ` C${c1.x} ${c1.y} ${c2.x} ${c2.y} ${p2.x} ${p2.y}`;
  }
  return d;
}

/** The segment of a line of points nearest to `at` (0 = the first one), and how far it is. */
export function nearestSegment(pts: Point[], at: Point): { index: number; distance: number } {
  let index = 0;
  let distance = Infinity;
  for (let i = 0; i < pts.length - 1; i++) {
    const p = pts[i] as Point;
    const q = pts[i + 1] as Point;
    const dx = q.x - p.x;
    const dy = q.y - p.y;
    const t = Math.max(0, Math.min(1, ((at.x - p.x) * dx + (at.y - p.y) * dy) / (dx * dx + dy * dy || 1)));
    const d = Math.hypot(p.x + t * dx - at.x, p.y + t * dy - at.y);
    if (d < distance) {
      distance = d;
      index = i;
    }
  }
  return { index, distance };
}

/** True if a line of points passes through a box. */
export function crossesBox(pts: Point[], b: { minX: number; minY: number; maxX: number; maxY: number }): boolean {
  const inside = (p: Point): boolean => p.x >= b.minX && p.x <= b.maxX && p.y >= b.minY && p.y <= b.maxY;
  if (pts.some(inside)) return true;
  for (let i = 0; i < pts.length - 1; i++) {
    // Clip the segment to the box (Liang-Barsky).
    const p = pts[i] as Point;
    const q = pts[i + 1] as Point;
    let t0 = 0;
    let t1 = 1;
    let hit = true;
    for (const [d, lo, hi] of [
      [q.x - p.x, b.minX - p.x, b.maxX - p.x],
      [q.y - p.y, b.minY - p.y, b.maxY - p.y],
    ] as const) {
      if (d === 0) {
        if (lo > 0 || hi < 0) hit = false;
        continue;
      }
      const a = lo / d;
      const c = hi / d;
      t0 = Math.max(t0, Math.min(a, c));
      t1 = Math.min(t1, Math.max(a, c));
      if (t0 > t1) hit = false;
    }
    if (hit) return true;
  }
  return false;
}

/** The side of the supply a hole or pin belongs to by its own name: the + and −
 *  rails of a breadboard, and power pins such as 5V and GND. */
export function polarity(e: Endpoint): "+" | "-" | null {
  if (e.type === "hole") {
    const h = splitHole(e.hole).hole;
    return /^[tb]p\d/.test(h) ? "+" : /^[tb]n\d/.test(h) ? "-" : null;
  }
  return pinPolarity(e.pin);
}

export function pinPolarity(pin: string): "+" | "-" | null {
  const n = pin.replace(/\.\d+$/, "");
  if (/^(GND|VSS|-|−)$/.test(n)) return "-";
  if (/^(5V|3V3|3\.3V|VCC|VDD|VIN|VBUS|VSYS|V\+|AVCC|\+)$/.test(n)) return "+";
  return null;
}
