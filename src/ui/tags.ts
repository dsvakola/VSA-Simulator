// Labels: small coloured capsules beside the parts, with the names the student
// gives them. A tip on the capsule points at its part.
//
// A label is kept in the settings of its part: `tag` is "1" when it shows,
// `tagAt` is how far its middle is from the middle of the part ("x,y"), and
// `tagColor` and `tagSize` say how it looks. Its text is the part's name.
import type { PlacedPart } from "../api";
import type { Point } from "../geometry";
import { el, setAttr } from "./svg";
import { darker } from "./wires";

/** Id, name, background and ink of the colours a label can have. */
export const TAG_COLORS: Array<[string, string, string, string]> = [
  ["yellow", "Yellow", "#ffd84d", "#3a2f00"],
  ["blue", "Blue", "#2f7de1", "#ffffff"],
  ["green", "Green", "#2e9e55", "#ffffff"],
  ["orange", "Orange", "#ff9a3c", "#3a1c00"],
  ["purple", "Purple", "#8b57d0", "#ffffff"],
  ["red", "Red", "#dc4046", "#ffffff"],
  ["teal", "Teal", "#0f9d92", "#ffffff"],
  ["pink", "Pink", "#f7a1c4", "#4d0f29"],
  ["grey", "Grey", "#5d6876", "#ffffff"],
  ["white", "White", "#ffffff", "#222222"],
];
/** Id, name and height of the letters (in 0.01 inch) of each size. */
export const TAG_SIZES: Array<[string, string, number]> = [
  ["s", "Small", 6],
  ["m", "Medium", 8],
  ["l", "Large", 11],
];
/** The settings of a part that belong to its label, not to the circuit. */
export const TAG_PROPS = ["tag", "tagAt", "tagColor", "tagSize"];

const FONT = '"Segoe UI", system-ui, Arial, sans-serif';

export interface TagBox {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

export const hasTag = (p: PlacedPart): boolean => p.props.tag === "1";
export const tagColor = (p: PlacedPart): [string, string, string, string] => TAG_COLORS.find(([id]) => id === p.props.tagColor) ?? (TAG_COLORS[0] as [string, string, string, string]);
export const tagSize = (p: PlacedPart): number => TAG_SIZES.find(([id]) => id === p.props.tagSize)?.[2] ?? 8;

/** How far the middle of a label is from the middle of its part. */
export function tagOffset(p: PlacedPart): Point | null {
  const [x, y] = (p.props.tagAt ?? "").split(",").map(Number);
  return x !== undefined && y !== undefined && Number.isFinite(x) && Number.isFinite(y) && p.props.tagAt ? { x, y } : null;
}
export const tagAt = (q: Point): string => `${Math.round(q.x * 2) / 2},${Math.round(q.y * 2) / 2}`;

/** The colour that the fewest labels have, for the next one. */
export function nextTagColor(parts: PlacedPart[]): string {
  const n = (id: string): number => parts.filter((p) => hasTag(p) && tagColor(p)[0] === id).length;
  // White and grey are only used when they are chosen.
  const list = TAG_COLORS.slice(0, 8).map(([id]) => id);
  return list.reduce((best, id) => (n(id) < n(best) ? id : best));
}

let pen: CanvasRenderingContext2D | null = null;
/** How wide a text is in letters of `size`. */
export function textWidth(text: string, size: number): number {
  pen ??= document.createElement("canvas").getContext("2d");
  if (!pen) return text.length * size * 0.56;
  pen.font = `600 100px ${FONT}`;
  return (pen.measureText(text).width * size) / 100;
}

/** The width and height of a capsule with this text. */
export const tagExtent = (text: string, size: number): { width: number; height: number } => {
  const height = size * 1.65;
  return { width: Math.max(height * 1.4, textWidth(text, size) + size * 1.3), height };
};

export const tagBox = (at: Point, text: string, size: number): TagBox => {
  const { width, height } = tagExtent(text, size);
  return { minX: at.x - width / 2, minY: at.y - height / 2, maxX: at.x + width / 2, maxY: at.y + height / 2 };
};

const clamp = (v: number, lo: number, hi: number): number => (lo > hi ? (lo + hi) / 2 : Math.max(lo, Math.min(hi, v)));

/** The outline of a capsule with a tip that points at the nearest edge of `part`. */
export function tagPath(at: Point, text: string, size: number, part: TagBox): string {
  const { width, height } = tagExtent(text, size);
  const r = height / 2;
  const x1 = at.x - width / 2;
  const x2 = at.x + width / 2;
  const y1 = at.y - r;
  const y2 = at.y + r;
  const pill = `M${x1 + r} ${y1}H${x2 - r}A${r} ${r} 0 0 1 ${x2 - r} ${y2}H${x1 + r}A${r} ${r} 0 0 1 ${x1 + r} ${y1}Z`;
  const tip = { x: clamp(at.x, part.minX, part.maxX), y: clamp(at.y, part.minY, part.maxY) };
  // The tip grows out of the capsule at the place nearest to the part.
  const root = { x: clamp(tip.x, x1 + r, x2 - r), y: at.y };
  const dx = tip.x - root.x;
  const dy = tip.y - root.y;
  const len = Math.hypot(dx, dy);
  if (len < r + 1) return pill;
  const half = Math.min(size * 0.5, r * 0.8);
  const nx = (-dy / len) * half;
  const ny = (dx / len) * half;
  // The same way round as the capsule, so the two make one shape.
  return `${pill}M${root.x + nx} ${root.y + ny}L${root.x - nx} ${root.y - ny}L${tip.x} ${tip.y}Z`;
}

/** The drawing of one label. */
export class TagView {
  readonly node = el("g", { class: "tag" });
  private readonly shadow = el("path", { fill: "#000000", "fill-opacity": 0.16, transform: "translate(0.5 0.9)" });
  private readonly edge = el("path", { "stroke-width": 1, "stroke-linejoin": "round" });
  private readonly fill = el("path");
  private readonly text = el("text", { "text-anchor": "middle", "font-weight": 600, "font-family": FONT });
  private readonly tip = el("title");

  constructor(id: string) {
    this.node.dataset.tag = id;
    this.tip.textContent = "Drag this label where you want it. Double-click it to write in it; right-click it for colours.";
    this.node.append(this.tip, this.shadow, this.edge, this.fill, this.text);
  }

  update(p: PlacedPart, text: string, at: Point, part: TagBox): void {
    const [, , fill, ink] = tagColor(p);
    const size = tagSize(p);
    const d = tagPath(at, text, size, part);
    for (const n of [this.shadow, this.edge, this.fill]) setAttr(n, "d", d);
    const rim = darker(fill, 0.7);
    setAttr(this.edge, "fill", rim);
    setAttr(this.edge, "stroke", rim);
    setAttr(this.fill, "fill", fill);
    setAttr(this.text, "fill", ink);
    setAttr(this.text, "font-size", String(size));
    setAttr(this.text, "x", String(at.x));
    setAttr(this.text, "y", String(at.y + size * 0.35));
    if (this.text.textContent !== text) this.text.textContent = text;
  }
}
