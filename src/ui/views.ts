// The drawings on the workspace. Each part, wire and breadboard keeps its own
// shapes, and only what changed is drawn again: tooltips and animations stay
// alive while a program runs, and large circuits stay quick.
import { holeName, type BreadboardLayout, type PartDef, type PartState, type PlacedPart, type Wire } from "../api";
import { PLACED_FLIPPED, circuitProps } from "../editor";
import { ABOVE, partTransform, pinLocal, toWorldPoint, type Point } from "../geometry";
import { partTitle, pinTitle } from "./names";
import { LEGS, legGrip, legPoints, legTip } from "./legs";
import { drawLive, drawPart } from "./parts";
import { ServoArm } from "./servoarm";
import { el, readableLive, setAttr, unmirrorText } from "./svg";
import { TAG_PROPS } from "./tags";
import { darker, wirePath } from "./wires";

/** Boards with sockets instead of pins: an empty socket is normal there, so
 *  only the ones in use are marked. */
const SOCKETS = new Set(["arduino-uno", "arduino-uno-smd", "arduino-mega"]);

/** What a part's drawing depends on besides the part itself. */
export interface PartLook {
  label: string;
  selected: boolean;
  /** Handles at the ends of its legs: the part is the only one selected. */
  grips: boolean;
  /** Pins ("part:pin") that are in a hole or joined to something. */
  connected: Set<string>;
  /** The simulation is running. */
  running: boolean;
  state: PartState | undefined;
  pressed: boolean;
  /** Can be worked with the mouse while simulating (button, knob, sensor). */
  clickable: boolean;
}

const line = (pts: Point[]): string => pts.map((q, i) => `${i ? "L" : "M"}${q.x} ${q.y}`).join(" ");

export class PartView {
  readonly node = el("g");
  private readonly outline = el("rect", { class: "part-outline", rx: 3 });
  private readonly body = el("g", { class: "part-body" });
  private readonly tip = el("title");
  private readonly live = el("g", { class: "part-live" });
  private readonly marks = el("g", { class: "part-marks" });
  private readonly hits = el("g", { class: "part-hits" });
  private bodyKey = "";
  private hitKey = "";
  private markKey = "";
  private liveKey = "";
  /** The arm of a servo while it runs. */
  private arm: ServoArm | null = null;
  /** The box of the drawing in the part's own coordinates, once it is known. */
  private drawn: { x: number; y: number; width: number; height: number } | null = null;

  constructor(
    readonly id: string,
    readonly def: PartDef,
  ) {
    this.node.dataset.part = id;
    this.node.append(this.tip, this.outline, this.body, this.live, this.marks, this.hits);
  }

  update(p: PlacedPart, look: PartLook): void {
    const { def } = this;
    setAttr(this.node, "transform", partTransform(p, def));
    const props = circuitProps(p);
    for (const k of ["label", "locked", ...TAG_PROPS]) delete props[k];
    const legs = JSON.stringify(p.legs ?? null);
    const bodyKey = `${JSON.stringify(props)}${legs}${p.flipH}${p.flipV}`;
    if (bodyKey !== this.bodyKey) {
      this.bodyKey = bodyKey;
      this.body.innerHTML = drawPart(def, p.props, p.legs);
      unmirrorText(this.body, p.flipH, p.flipV);
      this.drawn = null;
    }
    const what = partTitle(def, p.props);
    const tip = `${look.label}\n${what}`;
    if (this.tip.textContent !== tip) this.tip.textContent = tip;
    this.drawHits(p, look, what, legs);
    this.drawMarks(p, look, legs);
    this.drawState(p, look);
    if (look.selected) this.drawOutline();
    const running = look.running;
    const cls = [
      "part",
      look.selected && "selected",
      p.props.locked === "1" && "locked",
      running && look.clickable && "clickable",
      running && def.kind === "dc-motor" && look.state?.on && "spinning",
      running && def.kind === "servo" && look.state && look.state.channels.length > 0 && "live-servo",
    ].filter(Boolean);
    setAttr(this.node, "class", cls.join(" "));
  }

  /** The live effects: light, sound waves, a display's picture. */
  private drawState(p: PlacedPart, look: PartLook): void {
    const drawing = look.running ? drawLive(this.def, p.props, look.state, look.pressed) : "";
    const angle = this.def.kind === "servo" && look.running ? look.state?.channels[0] : undefined;
    // The drawing of a running servo stays; only its arm and its angle change.
    const key = `${p.flipH}${p.flipV}${p.rotation}${angle === undefined ? drawing : "arm"}`;
    if (key === this.liveKey) {
      if (angle !== undefined) this.arm?.turnTo(angle * 180);
      return;
    }
    this.liveKey = key;
    this.live.innerHTML = drawing;
    readableLive(this.live, p);
    const horn = this.live.querySelector(".servo-horn");
    const text = this.live.querySelector(".servo-angle");
    this.arm = horn && text && angle !== undefined ? new ServoArm(horn, text, angle * 180) : null;
  }

  /** The box of the drawing. It cannot be measured while the workspace is
   *  hidden; the part's plain box is used until then. */
  private measure(): { x: number; y: number; width: number; height: number } {
    if (this.drawn) return this.drawn;
    try {
      const b = this.body.getBBox();
      if (b.width && b.height) this.drawn = { x: b.x, y: b.y, width: b.width, height: b.height };
    } catch {
      // Not on the screen.
    }
    return this.drawn ?? { x: 0, y: 0, width: this.def.width, height: this.def.height };
  }

  /** The box round the drawing as it stands on the workspace. */
  box(p: PlacedPart): { minX: number; minY: number; maxX: number; maxY: number } {
    const b = this.measure();
    const at = [[b.x, b.y], [b.x + b.width, b.y], [b.x, b.y + b.height], [b.x + b.width, b.y + b.height]].map(([x = 0, y = 0]) => toWorldPoint(p, this.def, x, y));
    const xs = at.map((q) => q.x);
    const ys = at.map((q) => q.y);
    return { minX: Math.min(...xs), minY: Math.min(...ys), maxX: Math.max(...xs), maxY: Math.max(...ys) };
  }

  /** Fits the selection outline to the drawing. */
  private drawOutline(): void {
    const b = this.measure();
    const m = 2.5;
    setAttr(this.outline, "x", String(b.x - m));
    setAttr(this.outline, "y", String(b.y - m));
    setAttr(this.outline, "width", String(b.width + 2 * m));
    setAttr(this.outline, "height", String(b.height + 2 * m));
  }

  /** Invisible shapes that take the mouse: legs, their bends, and the pins. */
  private drawHits(p: PlacedPart, look: PartLook, what: string, legs: string): void {
    const key = `${legs}${look.selected}${look.grips}${what}`;
    if (key === this.hitKey) return;
    this.hitKey = key;
    const { def } = this;
    const out: SVGElement[] = [];
    for (const pin of Object.keys(LEGS[def.kind] ?? {})) {
      const pts = legPoints(def.kind, pin, p.legs);
      const hit = el("path", { d: line(pts), class: "leg-hit" });
      hit.dataset.pin = pin;
      out.push(hit);
      // Dots to drag, on legs that the student has bent.
      if (look.selected && p.legs?.[pin]) {
        pts.slice(1, -1).forEach((q, i) => {
          const b = el("circle", { cx: q.x, cy: q.y, r: 1.4, class: "leg-bend" });
          b.dataset.pin = pin;
          b.dataset.index = String(i);
          out.push(b);
        });
      }
    }
    for (const pin of look.grips ? Object.keys(LEGS[def.kind] ?? {}) : []) {
      const at = legGrip(def.kind, pin, p.legs);
      const end = pinLocal(p, def, pin);
      if (!at || !end) continue;
      const c = el("circle", { cx: at.x, cy: at.y, r: 2.5, class: "leg-grip" });
      c.dataset.pin = pin;
      const t = el("title");
      t.textContent = "Drag to make this leg longer or shorter";
      c.appendChild(t);
      // A small arrow each way along the leg.
      const turn = (Math.atan2(at.y - end.y, at.x - end.x) * 180) / Math.PI;
      out.push(c, el("path", { d: "M-1.5 0H1.5M-.7-.8L-1.5 0l.8.8M.7-.8L1.5 0l-.8.8", transform: `translate(${at.x} ${at.y}) rotate(${turn})`, class: "leg-arrow" }));
    }
    for (const pin of def.pins) {
      const at = pinLocal(p, def, pin.name) ?? pin;
      const c = el("circle", { cx: at.x, cy: at.y, r: 3.4, class: `pin-hit${LEGS[def.kind]?.[pin.name] ? " leg-end" : ""}` });
      c.dataset.pin = pin.name;
      const t = el("title");
      t.textContent = `${pinTitle(def, pin.name)} · ${what}`;
      c.appendChild(t);
      out.push(c);
    }
    this.hits.replaceChildren(...out);
  }

  /** The end of a leg or pin is green when it is connected and red when it is not. */
  private drawMarks(p: PlacedPart, look: PartLook, legs: string): void {
    const { def } = this;
    const on = def.pins.map((pin) => look.connected.has(`${p.id}:${pin.name}`));
    const key = legs + on.map((v) => (v ? "1" : "0")).join("");
    if (key === this.markKey) return;
    this.markKey = key;
    const out: SVGElement[] = [];
    def.pins.forEach((pin, i) => {
      const ok = on[i] ?? false;
      const cls = ok ? "pin-ok" : "pin-free";
      if (LEGS[def.kind]?.[pin.name]) {
        out.push(el("path", { d: legTip(def.kind, pin.name, p.legs), class: `leg-tip ${cls}` }));
      } else if (ok || !SOCKETS.has(def.kind)) {
        const at = pinLocal(p, def, pin.name) ?? pin;
        out.push(el("circle", { cx: at.x, cy: at.y, r: 1.6, class: cls }));
      }
    });
    this.marks.replaceChildren(...out);
  }

  /** The invisible circle over a pin, to light it up. */
  pinNode(pin: string): SVGElement | null {
    for (const n of this.hits.querySelectorAll<SVGElement>(".pin-hit")) if (n.dataset.pin === pin) return n;
    return null;
  }
}

export class WireView {
  readonly node = el("g");
  private readonly hit = el("path", { class: "wire-hit" });
  private readonly edge = el("path", { class: "wire-edge" });
  private readonly core = el("path", { class: "wire-core" });
  private readonly shine = el("path", { class: "wire-shine" });
  private readonly ends = { from: el("circle", { r: 2.1, class: "wire-end" }), to: el("circle", { r: 2.1, class: "wire-end" }) };
  private readonly grabs = { from: el("circle", { r: 4, class: "wire-grab" }), to: el("circle", { r: 4, class: "wire-grab" }) };
  private readonly bends = el("g");
  private bendKey = "";

  constructor(readonly id: string) {
    this.node.dataset.wire = id;
    this.grabs.from.dataset.end = "from";
    this.grabs.to.dataset.end = "to";
    this.node.append(this.hit, this.edge, this.core, this.shine, this.ends.from, this.ends.to, this.bends, this.grabs.from, this.grabs.to);
  }

  /** Draws the wire from `a` to `b` (workspace places of its two ends). */
  update(w: Wire, a: Point, b: Point, selected: boolean): void {
    const d = wirePath([a, ...w.points, b], w.curved);
    for (const p of [this.hit, this.edge, this.core, this.shine]) setAttr(p, "d", d);
    const rim = darker(w.color);
    setAttr(this.edge, "stroke", rim);
    setAttr(this.core, "stroke", w.color);
    for (const [end, at] of [["from", a], ["to", b]] as const) {
      for (const c of [this.ends[end], this.grabs[end]]) {
        setAttr(c, "cx", String(at.x));
        setAttr(c, "cy", String(at.y));
      }
      setAttr(this.ends[end], "fill", w.color);
      setAttr(this.ends[end], "stroke", rim);
    }
    const key = selected ? JSON.stringify(w.points) : "";
    if (key !== this.bendKey) {
      this.bendKey = key;
      this.bends.replaceChildren(
        ...(selected ? w.points : []).map((q, i) => {
          const c = el("circle", { cx: q.x, cy: q.y, r: 2.6, class: "wire-bend" });
          c.dataset.bend = String(i);
          return c;
        }),
      );
    }
    this.node.classList.add("wire");
    this.node.classList.toggle("selected", selected);
  }
}

/** The drawing of one breadboard, with the shapes of its holes and strips in
 *  the order of the layout, to light them up. */
export interface BoardDrawing {
  node: SVGGElement;
  holes: SVGCircleElement[];
  strips: SVGRectElement[];
}

/** One breadboard, in its own coordinates. `id` is null for the one that
 *  follows the pointer while it is dragged from the Parts bin. */
export function drawBreadboard(layout: BreadboardLayout, id: string | null): BoardDrawing {
  const g = el("g", { class: "breadboard" });
  if (id) g.dataset.bb = id;
  // Square corners and flat plastic.
  g.appendChild(el("rect", { x: 1.2, y: 1.6, width: layout.width, height: layout.height, class: "bb-shadow" }));
  g.appendChild(el("rect", { x: 0, y: 0, width: layout.width, height: layout.height, class: "bb-body" }));
  for (const y of [layout.channelY, ...layout.moreChannels]) {
    g.appendChild(el("rect", { x: 0, y, width: layout.width, height: layout.channelHeight, class: "bb-channel" }));
  }
  // Where two breadboards are pushed together.
  for (const y of layout.seams) g.appendChild(el("rect", { x: 0, y: y - 0.6, width: layout.width, height: 1.2, class: "bb-seam" }));
  for (const r of layout.rails) {
    const cls = r.polarity === "positive" ? "bb-rail-pos" : "bb-rail-neg";
    g.appendChild(el("line", { x1: 14, x2: layout.width - 14, y1: r.lineY, y2: r.lineY, class: cls }));
    for (const x of [8, layout.width - 8]) {
      const t = el("text", { x, y: r.y + 2.6, class: `bb-sign ${r.polarity}` });
      t.textContent = r.polarity === "positive" ? "+" : "−";
      g.appendChild(t);
    }
  }
  for (const label of layout.labels) {
    const t = el("text", { x: label.x, y: label.y, class: "bb-label" });
    t.textContent = label.text;
    g.appendChild(t);
  }
  // A band behind the holes of each strip: it shows which holes are joined.
  const boxes: Array<[number, number, number, number]> = [];
  for (const h of layout.holes) {
    const b = boxes[h.strip];
    if (b) {
      b[0] = Math.min(b[0], h.x);
      b[1] = Math.min(b[1], h.y);
      b[2] = Math.max(b[2], h.x);
      b[3] = Math.max(b[3], h.y);
    } else boxes[h.strip] = [h.x, h.y, h.x, h.y];
  }
  const strips = boxes.map(([x1, y1, x2, y2]) => el("rect", { x: x1 - 5, y: y1 - 5, width: x2 - x1 + 10, height: y2 - y1 + 10, rx: 3.5, class: "bb-strip" }));
  g.append(...strips);
  const holes: SVGCircleElement[] = [];
  for (const h of layout.holes) {
    // A countersunk hole: shaded ring (dark top, light bottom) round a black centre.
    const node = el("circle", { cx: h.x, cy: h.y, r: 3.3, class: "bb-hole" });
    if (id) node.dataset.hole = holeName(id, h.id);
    holes.push(node);
    g.append(node, el("circle", { cx: h.x, cy: h.y, r: 1.75, class: "bb-hole-core" }));
  }
  g.appendChild(el("rect", { x: -3, y: -3, width: layout.width + 6, height: layout.height + 6, class: "bb-select" }));
  return { node: g, holes, strips };
}

/** Parts that reach out of their box at the left: a USB socket, the ear of the servo. */
const LEFT: Record<string, number> = { "arduino-uno": 12, "arduino-uno-smd": 12, "arduino-mega": 12, servo: 10 };

/** A small picture of a part or breadboard, for the Parts bin and the Inspector. */
export function partPicture(def: PartDef, p: Pick<PlacedPart, "props"> & Partial<Pick<PlacedPart, "legs" | "flipH" | "flipV">>, margin = 6): string {
  const { width: w, height: h } = def;
  const body = el("g");
  body.innerHTML = drawPart(def, p.props, p.legs);
  if (p.flipH || p.flipV) {
    body.setAttribute("transform", `translate(${p.flipH ? w : 0} ${p.flipV ? h : 0}) scale(${p.flipH ? -1 : 1} ${p.flipV ? -1 : 1})`);
    unmirrorText(body, p.flipH === true, p.flipV === true);
  }
  const [above, left] = [ABOVE[def.kind] ?? 0, LEFT[def.kind] ?? 0];
  const room = { x1: p.flipH ? 0 : -left, y1: p.flipV ? 0 : -above, x2: p.flipH ? w + left : w, y2: p.flipV ? h + above : h };
  for (const pts of Object.values(p.legs ?? {})) {
    for (const q of pts) {
      room.x1 = Math.min(room.x1, p.flipH ? w - q.x : q.x);
      room.x2 = Math.max(room.x2, p.flipH ? w - q.x : q.x);
      room.y1 = Math.min(room.y1, p.flipV ? h - q.y : q.y);
      room.y2 = Math.max(room.y2, p.flipV ? h - q.y : q.y);
    }
  }
  const box = [room.x1 - margin, room.y1 - margin, room.x2 - room.x1 + 2 * margin, room.y2 - room.y1 + 2 * margin];
  return `<svg viewBox="${box.join(" ")}" preserveAspectRatio="xMidYMid meet" aria-hidden="true">${body.outerHTML}</svg>`;
}

/** A part as it looks when it is taken from the Parts bin. */
export const binPicture = (def: PartDef, props: Record<string, string> = {}): string => partPicture(def, { props, flipH: PLACED_FLIPPED.has(def.kind) });
