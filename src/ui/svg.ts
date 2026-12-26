// Small helpers for SVG drawing: making shapes, keeping the writing on
// mirrored parts readable, and copying a drawing into a stand-alone picture.
export const SVG_NS = "http://www.w3.org/2000/svg";

export function el<K extends keyof SVGElementTagNameMap>(tag: K, attrs: Record<string, string | number> = {}): SVGElementTagNameMap[K] {
  const node = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, String(v));
  return node;
}

/** Sets an attribute only when it changes, so nothing is redrawn for no reason. */
export function setAttr(node: Element, name: string, value: string): void {
  if (node.getAttribute(name) !== value) node.setAttribute(name, value);
}

/** A mirrored part would show its writing back to front. Each text and each
 *  display (class "readable") is put in a group that the style sheet mirrors
 *  again about its own centre. */
export function unmirrorText(body: SVGGElement, h: boolean, v: boolean, what = "text, .readable"): void {
  if (!h && !v) return;
  for (const t of body.querySelectorAll<SVGGraphicsElement>(what)) {
    const g = el("g", { class: `unmirror ${h ? "h" : ""}${v ? "v" : ""}` });
    t.replaceWith(g);
    g.appendChild(t);
  }
}

/** What a running part shows: displays as `unmirrorText` does it, and values
 *  (an angle, volts) also the right way up when the part is upside down. */
export function readableLive(live: SVGGElement, p: { flipH: boolean; flipV: boolean; rotation: number }): void {
  const turned = ((p.rotation % 360) + 360) % 360;
  const over = turned > 90 && turned < 270;
  unmirrorText(live, p.flipH, p.flipV, ".readable");
  unmirrorText(live, p.flipH !== over, p.flipV !== over, "text");
}

const STYLE_PROPS = [
  "fill",
  "fill-opacity",
  "stroke",
  "stroke-width",
  "stroke-opacity",
  "stroke-linecap",
  "stroke-linejoin",
  "stroke-dasharray",
  "opacity",
  "font-size",
  "font-family",
  "font-weight",
  "text-anchor",
  "dominant-baseline",
  "display",
  "visibility",
  "filter",
];
/** Written for the groups that turn mirrored text round. */
const TURN_PROPS = ["transform", "transform-box", "transform-origin"];

/** Aids on the screen that do not belong in a picture of the circuit. */
const NOT_EXPORTED = ".pin-hit, .leg-hit, .leg-bend, .part-outline, .part-marks, .wire-hit, .wire-grab, .wire-bend, .bb-strip, .bb-select, title";

/** Writes the computed look of each shape in `from` onto the same shape in `to`. */
function inlineStyles(from: Element, to: Element): void {
  if (from.matches(NOT_EXPORTED)) {
    to.setAttribute("data-drop", "1");
    return;
  }
  const cs = getComputedStyle(from);
  const props = from.classList.contains("unmirror") ? [...STYLE_PROPS, ...TURN_PROPS] : STYLE_PROPS;
  to.setAttribute("style", props.map((k) => `${k}:${cs.getPropertyValue(k)}`).join(";"));
  to.removeAttribute("class");
  const a = from.children;
  const b = to.children;
  for (let i = 0; i < a.length && i < b.length; i++) {
    const fa = a[i];
    const tb = b[i];
    if (fa && tb) inlineStyles(fa, tb);
  }
}

/** The layers of a drawing as a stand-alone SVG picture, with the program name
 *  in the corner. Sizes are in drawing units (100 = 1 inch). */
export function pictureOf(layers: SVGGElement[], caption: string): { svg: string; width: number; height: number } | null {
  let box: { x1: number; y1: number; x2: number; y2: number } | null = null;
  for (const l of layers) {
    if (!l.childElementCount) continue;
    const b = l.getBBox();
    if (!b.width && !b.height) continue;
    box = box
      ? { x1: Math.min(box.x1, b.x), y1: Math.min(box.y1, b.y), x2: Math.max(box.x2, b.x + b.width), y2: Math.max(box.y2, b.y + b.height) }
      : { x1: b.x, y1: b.y, x2: b.x + b.width, y2: b.y + b.height };
  }
  if (!box) return null;
  const pad = 12;
  const foot = 14;
  const x = box.x1 - pad;
  const y = box.y1 - pad;
  const width = box.x2 - box.x1 + 2 * pad;
  const height = box.y2 - box.y1 + 2 * pad + foot;
  // Copy the drawing with the page's styles written onto each shape, since
  // the picture is drawn without the page's style sheet.
  const out = el("g");
  for (const l of layers) {
    const copy = l.cloneNode(true) as SVGGElement;
    inlineStyles(l, copy);
    out.appendChild(copy);
  }
  for (const n of out.querySelectorAll("[data-drop]")) n.remove();
  const defs = document.querySelector("#vra-defs defs")?.innerHTML ?? "";
  const label = `<text x="${x + width - pad}" y="${y + height - 5}" text-anchor="end" font-size="9" font-weight="600" fill="#7a7f86" font-family="Segoe UI, Arial, sans-serif">${caption.replace(/[&<>]/g, "")}</text>`;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${x} ${y} ${width} ${height}" width="${width}" height="${height}"><defs>${defs}</defs>${out.outerHTML}${label}</svg>`;
  return { svg, width, height };
}
