// The workspace: breadboard, parts and wires on a zoomable SVG canvas.
//  - Drag parts from the palette; they snap into breadboard holes.
//  - Click a part to select it, drag to move it.
//  - Click a hole or pin, then another, to draw a jumper wire.
//  - Drag the middle of a wire to bend it (hold Shift for a right angle),
//    double-click a bend to remove it, drag a wire end to move it.
//  - Hover a hole or pin to light up everything connected to it.
//  - Drag the end of a bendable leg (LED, resistor...) to stretch it, drag the
//    middle of a leg to bend it. Alt+drag from a leg end draws a wire.
import { holeName, splitHole, type BreadboardKind, type BreadboardLayout, type BreadboardPlacement, type Endpoint, type Hole, type PartDef, type PlacedPart, type SimResult, type Wire } from "../api";
import type { Editor } from "../editor";
import { key, partBounds, partTransform, pinLocal, pinWorld, toLocalPoint, type Point } from "../geometry";
import { CONTROLS } from "./control";
import { partTitle, pinTitle } from "./names";
import { LEGS, drawLive, drawPart, legPoints } from "./parts";

const SVG_NS = "http://www.w3.org/2000/svg";
const MIN_ZOOM = 0.3;
const MAX_ZOOM = 12;
const SNAP_REACH = 32;
const UPRIGHT = { rotation: 0, flipH: false, flipV: false };

export interface WorkspaceEvents {
  onHover: (text: string) => void;
  onZoom: (percent: number) => void;
  onStatus: (text: string) => void;
  /** Right-click on the workspace; the selection is already updated. */
  onContextMenu: (clientX: number, clientY: number) => void;
  /** A push button pressed or released while the simulation runs. */
  onPress: (partId: string, down: boolean) => void;
  /** Pointer position on the workspace, in inches. */
  onPointer: (x: number, y: number) => void;
  /** Click on an LDR, thermistor or potentiometer while simulating. */
  onControl: (partId: string, clientX: number, clientY: number) => void;
  /** Double-click on a part that has a properties dialog (the DC supply). */
  onPartDialog: (partId: string) => void;
}

/** Parts the student can work with the mouse while the simulation runs. */
const BUTTONS = new Set(["push-button", "push-button-2pin"]);
/** Switches that flip each time they are clicked while simulating. */
export const TOGGLES = new Set(["slide-switch", "switch-spst", "switch-spdt", "switch-dpdt"]);
/** The two knobs of the DC supply: how far each turns per pixel dragged or per wheel step. */
const KNOBS: Record<string, { title: string; start: number; perPx: number; wheel: number; clamp: (v: number) => number; show: (v: number) => string }> = {
  volts: {
    title: "Supply voltage",
    start: 5,
    perPx: 0.1,
    wheel: 0.1,
    clamp: (v) => Math.round(Math.min(30, Math.max(0, v)) * 10) / 10,
    show: (v) => `${v.toFixed(1)} V`,
  },
  current: {
    title: "Current limit",
    start: 1,
    perPx: 0.02,
    wheel: 0.01,
    clamp: (v) => Math.round(Math.min(5, Math.max(0.01, v)) * 100) / 100,
    show: (v) => `${v.toFixed(2)} A`,
  },
};
/** Parts that open a properties dialog on double-click. */
const DIALOGS = new Set(["dc-supply"]);

const fmtV = (v: number): string => `${v.toFixed(Math.abs(v) < 10 ? 2 : 1)} V`;

function el<K extends keyof SVGElementTagNameMap>(tag: K, attrs: Record<string, string | number>): SVGElementTagNameMap[K] {
  const node = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, String(v));
  return node;
}

type Drag =
  | { mode: "pan"; x: number; y: number; panX: number; panY: number }
  | { mode: "move"; id: string; dx: number; dy: number; moved: boolean; sx: number; sy: number }
  | { mode: "bend"; id: string; index: number; points: Point[]; moved: boolean; sx: number; sy: number }
  | { mode: "end"; id: string; end: "from" | "to"; moved: boolean; sx: number; sy: number }
  | { mode: "wire"; from: Endpoint; sx: number; sy: number; moved: boolean }
  | { mode: "press"; id: string }
  | {
      mode: "board";
      id: string;
      sx: number;
      sy: number;
      moved: boolean;
      start: { board: Point; parts: Map<string, Point>; bends: Map<string, Point[]> };
    }
  | { mode: "knob"; id: string; prop: string; start: number; sx: number; sy: number; moved: boolean }
  | { mode: "leg"; id: string; pin: string; index: number; points: Point[]; isEnd: boolean; moved: boolean; sx: number; sy: number };

/** How close (in 0.01 inch) a dragged leg end must come to a hole to drop into it. */
const LEG_SNAP = 6;
/** A pin within this distance (0.35 of the hole pitch) of a hole's centre sits
 *  in it, nearest hole first. The same as HOLE_REACH in vra-core's netlist. */
const HOLE_REACH = 3.5;
/** Holes sit 0.04 inch past the 0.1 inch grid lines (as Rust lays them out),
 *  on every breadboard, since breadboards move in whole 0.1 inch steps. */
const HOLE_OFFSET = 4;

/** A breadboard with its layout, as placed on the workspace. */
export interface PlacedBreadboard {
  placement: BreadboardPlacement;
  layout: BreadboardLayout;
}

/** The holes of every breadboard, in workspace units, strips numbered one
 *  breadboard after another in list order (the same as the Rust netlist). */
interface Boards {
  holes: Hole[];
  stripCount: number;
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

export class Workspace {
  private readonly svg: SVGSVGElement;
  private readonly world: SVGGElement;
  private readonly bbLayer: SVGGElement;
  private readonly partsLayer: SVGGElement;
  private readonly wiresLayer: SVGGElement;
  private readonly overlay: SVGGElement;
  private board: Boards | null = null;
  private boardNodes = new Map<string, SVGGElement>();
  private boardShape = "";
  private holeNodes: SVGCircleElement[] = [];
  /** The hole or pin a wire or leg would connect to if dropped now. */
  private target: Element | null = null;
  private holeByKey = new Map<string, Hole>();
  private holeById = new Map<string, number>();
  private stripHoles: number[][] = [];
  private lit: Element[] = [];
  private zoom = 1;
  private panX = 0;
  private panY = 0;
  private drag: Drag | null = null;
  private wireStart: Endpoint | null = null;
  private ghost: { kind: string; node: SVGGElement } | null = null;
  private fitted = false;
  wireColor = "#1e6fd9";
  /** New wires start as smooth curves instead of straight lines. */
  curvyWires = false;
  /** Parts snap to the 0.1 inch grid and into holes. Off: they move freely. */
  alignToGrid = true;
  /** Latest simulation result while running, else null. */
  sim: SimResult | null = null;
  pressed = new Set<string>();
  private grid: SVGPatternElement;

  constructor(
    host: HTMLElement,
    private readonly editor: Editor,
    private readonly events: WorkspaceEvents,
  ) {
    this.svg = el("svg", { class: "workspace-svg", role: "img", "aria-label": "Circuit workspace" });
    // Grid of 0.1 inch lines with a stronger line every inch, like Fritzing.
    const defs = el("defs", {});
    this.grid = el("pattern", { id: "ws-grid", width: 100, height: 100, patternUnits: "userSpaceOnUse" });
    let minor = "";
    for (let i = 10; i < 100; i += 10) minor += `M${i} 0V100M0 ${i}H100`;
    this.grid.appendChild(el("path", { d: minor, class: "grid-minor" }));
    this.grid.appendChild(el("path", { d: "M0 0V100M0 0H100", class: "grid-major" }));
    defs.appendChild(this.grid);
    this.svg.appendChild(defs);
    this.svg.appendChild(el("rect", { width: "100%", height: "100%", fill: "url(#ws-grid)", class: "grid-rect" }));
    this.world = el("g", {});
    this.bbLayer = el("g", {});
    this.partsLayer = el("g", {});
    this.wiresLayer = el("g", {});
    this.overlay = el("g", { class: "overlay" });
    this.world.append(this.bbLayer, this.partsLayer, this.wiresLayer, this.overlay);
    this.svg.appendChild(this.world);
    host.appendChild(this.svg);

    this.svg.addEventListener("wheel", (e) => this.onWheel(e), { passive: false });
    this.svg.addEventListener("pointerdown", (e) => this.onPointerDown(e));
    this.svg.addEventListener("pointermove", (e) => this.onPointerMove(e));
    this.svg.addEventListener("pointerup", (e) => this.onPointerUp(e));
    this.svg.addEventListener("pointercancel", (e) => this.onPointerUp(e));
    this.svg.addEventListener("pointerover", (e) => this.onHover(e));
    this.svg.addEventListener("pointerleave", () => this.clearLit());
    this.svg.addEventListener("dblclick", (e) => this.onDoubleClick(e));
    this.svg.addEventListener("contextmenu", (e) => e.preventDefault());
    new ResizeObserver(() => (this.fitted ? this.apply() : this.fit())).observe(host);
  }

  // ---------- Breadboard ----------

  /** Shows the breadboards. Moving one only shifts its drawing; a change of
   *  size or number redraws them all. */
  setBreadboards(list: PlacedBreadboard[]): void {
    const shape = list.map((b) => `${b.placement.id}:${b.placement.kind}`).join(",");
    if (shape !== this.boardShape) {
      this.boardShape = shape;
      this.bbLayer.replaceChildren();
      this.boardNodes.clear();
      this.holeNodes = [];
      for (const { placement, layout } of list) {
        const g = this.drawBreadboard(layout, placement.id);
        this.boardNodes.set(placement.id, g);
        this.bbLayer.appendChild(g);
      }
    }
    // Hole positions on the workspace.
    const holes: Hole[] = [];
    let strips = 0;
    let box: Omit<Boards, "holes" | "stripCount"> | null = null;
    for (const { placement: p, layout } of list) {
      this.boardNodes.get(p.id)?.setAttribute("transform", `translate(${p.x} ${p.y})`);
      for (const h of layout.holes) holes.push({ id: holeName(p.id, h.id), x: h.x + p.x, y: h.y + p.y, strip: h.strip + strips });
      strips += layout.stripCount;
      const b = { minX: p.x, minY: p.y, maxX: p.x + layout.width, maxY: p.y + layout.height };
      box = box ? { minX: Math.min(box.minX, b.minX), minY: Math.min(box.minY, b.minY), maxX: Math.max(box.maxX, b.maxX), maxY: Math.max(box.maxY, b.maxY) } : b;
    }
    this.board = list.length && box ? { holes, stripCount: strips, ...box } : null;
    this.holeByKey.clear();
    this.holeById.clear();
    this.stripHoles = Array.from({ length: strips }, () => []);
    holes.forEach((h, i) => {
      this.holeByKey.set(key(h.x, h.y), h);
      this.holeById.set(h.id, i);
      this.stripHoles[h.strip]?.push(i);
    });
    this.markSelectedBoard();
    if (!this.fitted) this.fit();
  }

  /** One breadboard, in its own coordinates. `id` is null for the outline
   *  that follows the pointer while one is dragged from the Parts bin. */
  private drawBreadboard(layout: BreadboardLayout, id: string | null): SVGGElement {
    const g = el("g", { class: "breadboard" });
    if (id) g.dataset.bb = id;
    // Square corners and flat plastic, as in Fritzing.
    g.appendChild(el("rect", { x: 1.2, y: 1.6, width: layout.width, height: layout.height, class: "bb-shadow" }));
    g.appendChild(el("rect", { x: 0, y: 0, width: layout.width, height: layout.height, class: "bb-body" }));
    for (const y of [layout.channelY, ...(layout.moreChannels ?? [])]) {
      g.appendChild(el("rect", { x: 0, y, width: layout.width, height: layout.channelHeight, class: "bb-channel" }));
    }
    // Where two breadboards are pushed together.
    for (const y of layout.seams ?? []) {
      g.appendChild(el("rect", { x: 0, y: y - 0.6, width: layout.width, height: 1.2, class: "bb-seam" }));
    }
    for (const r of layout.rails) {
      g.appendChild(
        el("line", { x1: 14, x2: layout.width - 14, y1: r.lineY, y2: r.lineY, class: r.polarity === "positive" ? "bb-rail-pos" : "bb-rail-neg" }),
      );
      const sign = r.polarity === "positive" ? "+" : "−";
      for (const x of [8, layout.width - 8]) {
        const t = el("text", { x, y: r.y + 2.6, class: `bb-sign ${r.polarity}` });
        t.textContent = sign;
        g.appendChild(t);
      }
    }
    for (const label of layout.labels) {
      const t = el("text", { x: label.x, y: label.y, class: "bb-label" });
      t.textContent = label.text;
      g.appendChild(t);
    }
    for (const h of layout.holes) {
      // A countersunk hole: shaded ring (dark top, light bottom) round a black centre.
      const node = el("circle", { cx: h.x, cy: h.y, r: 3.3, class: "bb-hole" });
      if (id) {
        node.dataset.hole = holeName(id, h.id);
        this.holeNodes.push(node);
      }
      g.append(node, el("circle", { cx: h.x, cy: h.y, r: 1.75, class: "bb-hole-core" }));
    }
    g.appendChild(el("rect", { x: -3, y: -3, width: layout.width + 6, height: layout.height + 6, class: "bb-select" }));
    return g;
  }

  private markSelectedBoard(): void {
    const sel = this.editor.selection;
    for (const [id, g] of this.boardNodes) g.classList.toggle("selected", sel?.type === "breadboard" && sel.id === id);
  }

  /** How a hole is named to students: "a12", or "a12 on Half breadboard 2"
   *  when there is more than one breadboard. */
  private holeText(name: string): string {
    const { board, hole } = splitHole(name);
    if (this.editor.project.breadboards.length < 2) return hole;
    const b = this.editor.breadboard(board);
    return b ? `${hole} on ${this.editor.breadboardLabel(b)}` : hole;
  }

  // ---------- Drawing parts and wires ----------

  render(): void {
    const ed = this.editor;
    this.partsLayer.replaceChildren();
    for (const p of ed.project.parts) {
      const def = ed.defs.get(p.kind);
      if (!def) continue;
      const node = this.partNode(p, def, ed.selection?.type === "part" && ed.selection.id === p.id);
      this.partsLayer.appendChild(node);
      if (p.flipH || p.flipV) unmirrorText(node, p.flipH, p.flipV);
    }
    this.wiresLayer.replaceChildren();
    for (const w of ed.project.wires) {
      const a = this.endpointPos(w.from);
      const b = this.endpointPos(w.to);
      if (!a || !b) continue;
      const selected = ed.selection?.type === "wire" && ed.selection.id === w.id;
      const g = el("g", { class: `wire${selected ? " selected" : ""}` });
      g.dataset.wire = w.id;
      const pts = [a, ...(w.points ?? []), b];
      const d = this.wirePath(pts, w.curved);
      g.appendChild(el("path", { d, class: "wire-hit" }));
      g.appendChild(el("path", { d, class: "wire-shadow" }));
      g.appendChild(el("path", { d, class: "wire-core", stroke: w.color }));
      g.appendChild(el("path", { d, class: "wire-shine" }));
      const endA = el("circle", { cx: a.x, cy: a.y, r: 2.4, class: "wire-end", fill: w.color });
      endA.dataset.end = "from";
      const endB = el("circle", { cx: b.x, cy: b.y, r: 2.4, class: "wire-end", fill: w.color });
      endB.dataset.end = "to";
      g.append(endA, endB);
      if (selected) {
        (w.points ?? []).forEach((pt, i) => {
          const h = el("circle", { cx: pt.x, cy: pt.y, r: 2.6, class: "wire-bend" });
          h.dataset.bend = String(i);
          g.appendChild(h);
        });
      }
      this.wiresLayer.appendChild(g);
    }
    this.markOccupiedHoles();
    this.markSelectedBoard();
  }

  private partNode(p: PlacedPart, def: PartDef, selected: boolean): SVGGElement {
    const g = el("g", { class: `part${selected ? " selected" : ""}`, transform: partTransform(p, def) });
    g.dataset.part = p.id;
    if (selected) {
      g.appendChild(el("rect", { x: -4, y: -4, width: def.width + 8, height: def.height + 8, rx: 4, class: "part-outline" }));
    }
    const body = el("g", { class: "part-body" });
    body.innerHTML = drawPart(def, p.props, p.legs);
    const what = partTitle(def, p.props);
    const tip = el("title", {});
    tip.textContent = `${what} (${this.editor.label(p)})`;
    body.prepend(tip);
    g.appendChild(body);
    if (this.sim) {
      const st = this.sim.parts[p.id];
      const live = drawLive(def, p.props, st, this.pressed.has(p.id));
      if (live) {
        const fx = el("g", { class: "part-live" });
        fx.innerHTML = live;
        g.appendChild(fx);
      }
      if (def.kind === "dc-motor" && st?.on) g.classList.add("spinning");
      if (def.kind === "servo" && st && st.channels.length > 0) g.classList.add("live-servo");
      if (BUTTONS.has(def.kind) || TOGGLES.has(def.kind) || CONTROLS[def.kind]) g.classList.add("clickable");
    }
    if (selected) {
      // Green dot on pins that are connected, red on pins that are not (as in Fritzing).
      const nets = this.editor.connections?.nets ?? [];
      const pinHoles = this.editor.connections?.pinHoles ?? {};
      for (const pin of def.pins) {
        const k = `${p.id}:${pin.name}`;
        const net = nets.find((n) => n.pins.includes(k));
        const ok = pinHoles[k] !== undefined || (net !== undefined && (net.pins.length > 1 || net.strips.length > 0));
        const at = pinLocal(p, def, pin.name) ?? pin;
        g.appendChild(el("circle", { cx: at.x, cy: at.y, r: 1.6, class: ok ? "pin-ok" : "pin-free" }));
      }
    }
    // Bendable legs: a wide invisible stroke to grab, and handles on the bends.
    for (const pin of Object.keys(LEGS[def.kind] ?? {})) {
      const pts = legPoints(def.kind, pin, p.legs);
      const hit = el("path", { d: pts.map((q, i) => `${i ? "L" : "M"}${q.x} ${q.y}`).join(" "), class: "leg-hit" });
      hit.dataset.part = p.id;
      hit.dataset.pin = pin;
      g.appendChild(hit);
      if (selected) {
        pts.slice(1, -1).forEach((q, i) => {
          const b = el("circle", { cx: q.x, cy: q.y, r: 1.4, class: "leg-bend" });
          b.dataset.part = p.id;
          b.dataset.pin = pin;
          b.dataset.index = String(i);
          g.appendChild(b);
        });
      }
    }
    for (const pin of def.pins) {
      const at = pinLocal(p, def, pin.name) ?? pin;
      const c = el("circle", { cx: at.x, cy: at.y, r: 3.4, class: "pin-hit" });
      c.dataset.part = p.id;
      c.dataset.pin = pin.name;
      const t = el("title", {});
      t.textContent = `${pinTitle(def, pin.name)} · ${what}`;
      c.appendChild(t);
      g.appendChild(c);
    }
    return g;
  }

  /** Straight segments through the bend points, or a smooth curve through them. */
  private wirePath(pts: Point[], curved: boolean): string {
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

  private endpointPos(e: Endpoint): Point | null {
    if (e.type === "hole") {
      const i = this.holeById.get(e.hole);
      const h = i === undefined ? undefined : this.board?.holes[i];
      return h ? { x: h.x, y: h.y } : null;
    }
    const p = this.editor.part(e.part);
    const def = p ? this.editor.defs.get(p.kind) : undefined;
    return p && def ? pinWorld(p, def, e.pin) : null;
  }

  /** Holes with a pin or wire in them are drawn filled, like a real board. */
  private markOccupiedHoles(): void {
    for (const n of this.holeNodes) n.classList.remove("used", "strip-used");
    const holes = new Set(Object.values(this.editor.connections?.pinHoles ?? {}));
    for (const w of this.editor.project.wires) {
      for (const e of [w.from, w.to]) if (e.type === "hole") holes.add(e.hole);
    }
    for (const hole of holes) {
      const i = this.holeById.get(hole);
      const h = i === undefined ? undefined : this.board?.holes[i];
      if (i === undefined || !h) continue;
      for (const j of this.stripHoles[h.strip] ?? []) this.holeNodes[j]?.classList.add("strip-used");
      this.holeNodes[i]?.classList.add("used");
    }
  }

  /** Voltage at a hole or pin while simulating, for the status bar. */
  private voltageAt(endpoint: Endpoint): number | null {
    const sim = this.sim;
    if (!sim) return null;
    if (endpoint.type === "pin") return sim.pins[`${endpoint.part}:${endpoint.pin}`] ?? null;
    const i = this.holeById.get(endpoint.hole);
    const strip = i === undefined ? undefined : this.board?.holes[i]?.strip;
    const net = this.editor.connections?.nets.find((n) => strip !== undefined && n.strips.includes(strip));
    const pin = net?.pins[0];
    return pin ? (sim.pins[pin] ?? null) : null;
  }

  // ---------- View ----------

  zoomBy(factor: number): void {
    const r = this.svg.getBoundingClientRect();
    this.zoomAround(r.width / 2, r.height / 2, factor);
  }

  /** The whole circuit as a stand-alone SVG picture for File > Export:
   *  breadboard, parts and wires, no grid, no selection marks, with the
   *  program name in the corner. Sizes are in drawing units (100 = 1 inch). */
  exportSvg(caption: string): { svg: string; width: number; height: number } | null {
    this.clearLit();
    const layers = [this.bbLayer, this.partsLayer, this.wiresLayer];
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
    // The green marks on holes in use are a screen aid only: leave them out.
    const marked = this.holeNodes.filter((n) => n.classList.contains("used") || n.classList.contains("strip-used"));
    const was = marked.map((n) => [n.classList.contains("used"), n.classList.contains("strip-used")] as const);
    for (const n of marked) n.classList.remove("used", "strip-used");
    const out = el("g", {});
    for (const l of layers) {
      const copy = l.cloneNode(true) as SVGGElement;
      inlineStyles(l, copy);
      out.appendChild(copy);
    }
    marked.forEach((n, i) => {
      n.classList.toggle("used", was[i]?.[0] ?? false);
      n.classList.toggle("strip-used", was[i]?.[1] ?? false);
    });
    for (const n of out.querySelectorAll("[data-drop], title")) n.remove();
    const defs = document.querySelector("#vra-defs defs")?.innerHTML ?? "";
    const label = `<text x="${x + width - pad}" y="${y + height - 5}" text-anchor="end" font-size="9" font-weight="600" fill="#7a7f86" font-family="Segoe UI, Arial, sans-serif">${caption.replace(/[&<>]/g, "")}</text>`;
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${x} ${y} ${width} ${height}" width="${width}" height="${height}"><defs>${defs}</defs>${out.outerHTML}${label}</svg>`;
    return { svg, width, height };
  }

  fit(): void {
    const r = this.svg.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) return;
    let minX = this.board?.minX ?? Infinity;
    let minY = this.board?.minY ?? Infinity;
    let maxX = this.board?.maxX ?? -Infinity;
    let maxY = this.board?.maxY ?? -Infinity;
    for (const p of this.editor.project.parts) {
      const def = this.editor.defs.get(p.kind);
      if (!def) continue;
      const b = partBounds(p, def);
      minX = Math.min(minX, b.minX);
      minY = Math.min(minY, b.minY);
      maxX = Math.max(maxX, b.maxX);
      maxY = Math.max(maxY, b.maxY);
    }
    if (!Number.isFinite(minX)) {
      minX = 0;
      minY = 0;
      maxX = 300;
      maxY = 200;
    }
    const pad = 40;
    this.fitted = true;
    // An empty work area with no breadboard still gets a sensible zoom.
    const w = Math.max(maxX - minX, 300);
    const h = Math.max(maxY - minY, 200);
    this.zoom = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, Math.min((r.width - pad * 2) / w, (r.height - pad * 2) / h)));
    this.panX = (r.width - w * this.zoom) / 2 - minX * this.zoom;
    this.panY = (r.height - h * this.zoom) / 2 - minY * this.zoom;
    this.apply();
  }

  /** Real size on screen: 0.1 inch of circuit is 0.1 inch on the monitor (96 px per inch). */
  actualSize(): void {
    const r = this.svg.getBoundingClientRect();
    this.zoomAround(r.width / 2, r.height / 2, 0.96 / this.zoom);
  }

  private apply(): void {
    this.grid.setAttribute("patternTransform", `translate(${this.panX} ${this.panY}) scale(${this.zoom})`);
    this.world.setAttribute("transform", `translate(${this.panX} ${this.panY}) scale(${this.zoom})`);
    this.events.onZoom(Math.round(this.zoom * 100));
  }

  private zoomAround(cx: number, cy: number, factor: number): void {
    const next = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, this.zoom * factor));
    const k = next / this.zoom;
    this.panX = cx - (cx - this.panX) * k;
    this.panY = cy - (cy - this.panY) * k;
    this.zoom = next;
    this.apply();
  }

  private toWorld(clientX: number, clientY: number): Point {
    const r = this.svg.getBoundingClientRect();
    return { x: (clientX - r.left - this.panX) / this.zoom, y: (clientY - r.top - this.panY) / this.zoom };
  }

  private viewCentre(): Point {
    const r = this.svg.getBoundingClientRect();
    return this.toWorld(r.left + r.width / 2, r.top + r.height / 2);
  }

  // ---------- Snapping ----------

  /** Where a part should go if its corner is dropped at (x, y). Parts made for
   *  breadboards snap so every pin lands in a hole; others snap to a grid. */
  snap(def: PartDef, part: Pick<PlacedPart, "rotation" | "flipH" | "flipV" | "legs">, x: number, y: number): Point {
    if (!this.alignToGrid) return { x, y };
    const probe: PlacedPart = { id: "", kind: def.kind, x, y, rotation: part.rotation, flipH: part.flipH, flipV: part.flipV, props: {} };
    if (part.legs) probe.legs = part.legs;
    const first = def.pins[0];
    if (def.breadboardFriendly && first) {
      const fp = pinWorld(probe, def, first.name);
      if (fp) {
        const pitch = 10;
        // Try the holes nearest the first pin; take the first where every pin fits.
        const near = (this.board?.holes ?? [])
          .map((h) => ({ h, d: Math.hypot(h.x - fp.x, h.y - fp.y) }))
          .filter((c) => c.d < SNAP_REACH)
          .sort((a, b) => a.d - b.d);
        for (const { h } of near) {
          const sx = x + h.x - fp.x;
          const sy = y + h.y - fp.y;
          const moved: PlacedPart = { ...probe, x: sx, y: sy };
          // The rails are not on the terminal rows' 0.1 inch grid, so a pin
          // counts as in a hole within HOLE_REACH, as in the Rust netlist.
          const allIn = def.pins.every((pin) => {
            const w = pinWorld(moved, def, pin.name);
            return w !== null && (this.holeByKey.has(key(w.x, w.y)) || this.nearHole(w) !== null);
          });
          if (allIn) return { x: sx, y: sy };
        }
        // Not over a breadboard: keep pins on the holes' 0.1 inch grid anyway,
        // so the part drops straight into holes when a breadboard comes under it.
        const on = (v: number): number => Math.round((v - HOLE_OFFSET) / pitch) * pitch + HOLE_OFFSET;
        return { x: x + on(fp.x) - fp.x, y: y + on(fp.y) - fp.y };
      }
    }
    return { x: Math.round(x / 10) * 10, y: Math.round(y / 10) * 10 };
  }

  /** The hole a pin at `w` sits in: the nearest within HOLE_REACH, or null. */
  private nearHole(w: Point): Hole | null {
    let best: Hole | null = null;
    let bestD = HOLE_REACH;
    for (const h of this.board?.holes ?? []) {
      const d = Math.hypot(h.x - w.x, h.y - w.y);
      if (d <= bestD) {
        bestD = d;
        best = h;
      }
    }
    return best;
  }

  /** Snaps a placed part where it is (after turning or flipping). */
  snapPart(p: PlacedPart): Point {
    const def = this.editor.defs.get(p.kind);
    return def ? this.snap(def, p, p.x, p.y) : { x: p.x, y: p.y };
  }

  // ---------- Placing from the palette ----------

  /** Starts placing a part picked in the palette. It follows the pointer and
   *  is dropped where the pointer is released over the workspace. */
  beginPlace(kind: string, e: PointerEvent, props: Record<string, string> = {}): void {
    const def = this.editor.defs.get(kind);
    if (!def) return;
    const start = { x: e.clientX, y: e.clientY };
    let dragging = false;
    const move = (ev: PointerEvent): void => {
      if (!dragging && Math.hypot(ev.clientX - start.x, ev.clientY - start.y) > 4) {
        dragging = true;
        const node = el("g", { class: "ghost" });
        node.innerHTML = drawPart(def, props);
        this.overlay.appendChild(node);
        this.ghost = { kind, node };
        document.body.classList.add("placing");
      }
      if (dragging && this.ghost) {
        const w = this.toWorld(ev.clientX, ev.clientY);
        const s = this.snap(def, UPRIGHT, w.x - def.width / 2, w.y - def.height / 2);
        this.ghost.node.setAttribute("transform", `translate(${s.x} ${s.y})`);
        const r = this.svg.getBoundingClientRect();
        const inside = ev.clientX >= r.left && ev.clientX <= r.right && ev.clientY >= r.top && ev.clientY <= r.bottom;
        this.ghost.node.style.display = inside ? "" : "none";
      }
    };
    const up = (ev: PointerEvent): void => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      document.body.classList.remove("placing");
      this.ghost?.node.remove();
      this.ghost = null;
      const r = this.svg.getBoundingClientRect();
      const inside = ev.clientX >= r.left && ev.clientX <= r.right && ev.clientY >= r.top && ev.clientY <= r.bottom;
      let at: Point | null = null;
      if (!dragging) {
        // A plain click: put the part in the middle of the view.
        const c = this.viewCentre();
        at = { x: c.x - def.width / 2, y: c.y - def.height / 2 };
      } else if (inside) {
        const w = this.toWorld(ev.clientX, ev.clientY);
        at = { x: w.x - def.width / 2, y: w.y - def.height / 2 };
      }
      if (at) {
        const s = this.snap(def, UPRIGHT, at.x, at.y);
        const p = this.editor.addPart(kind, s.x, s.y, props);
        if (p) this.events.onStatus(`${this.editor.label(p)} added. Drag to move, Ctrl+R to rotate, right-click for more.`);
      }
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  // ---------- Pointer handling ----------

  /** The hole or pin under the pointer, looking through wire bodies (not wire ends). */
  private endpointUnder(x: number, y: number): Endpoint | null {
    for (const node of document.elementsFromPoint(x, y)) {
      const ep = this.endpointFrom(node);
      if (ep) return ep;
      if (node.classList.contains("wire-hit") || node.classList.contains("wire-shadow") || node.classList.contains("wire-core")) continue;
      if (node.closest("g.wire")) continue;
      // The body of a part covers what lies under it: a click there never
      // reaches a breadboard hole hidden below.
      if (node.closest("g.part")) break;
      if (node === this.svg) break;
    }
    return null;
  }

  private endpointFrom(target: EventTarget | null): Endpoint | null {
    if (!(target instanceof Element)) return null;
    // A wire end stands for the hole or pin it is plugged into.
    const end = (target as SVGElement).dataset?.end;
    if (end === "from" || end === "to") {
      const id = target.closest<SVGGElement>("g.wire")?.dataset.wire;
      const w = id ? this.editor.wire(id) : undefined;
      if (w) return w[end];
    }
    const hole = (target as HTMLElement | SVGElement).dataset?.hole;
    if (hole) return { type: "hole", hole };
    if (target.classList.contains("pin-hit")) {
      const d = (target as SVGElement).dataset;
      if (d.part && d.pin) return { type: "pin", part: d.part, pin: d.pin };
    }
    return null;
  }

  private onPointerDown(e: PointerEvent): void {
    if (e.button === 1) {
      this.startPan(e);
      return;
    }
    const target = e.target as Element;
    if (e.button === 2) {
      this.cancelWire();
      const wireId = target.closest<SVGGElement>("g.wire")?.dataset.wire;
      const partId = target.closest<SVGGElement>("g.part")?.dataset.part;
      const bbId = target.closest<SVGGElement>("g.breadboard")?.dataset.bb;
      this.editor.select(
        wireId ? { type: "wire", id: wireId } : partId ? { type: "part", id: partId } : bbId ? { type: "breadboard", id: bbId } : null,
      );
      this.events.onContextMenu(e.clientX, e.clientY);
      return;
    }
    if (e.button !== 0) return;
    e.preventDefault();
    // The knobs of the DC supply turn with the mouse, simulating or not.
    const knob = target.closest<SVGGElement>(".supply-knob");
    const kp = knob ? this.editor.part(target.closest<SVGGElement>("g.part")?.dataset.part ?? "") : undefined;
    if (knob && kp && !this.wireStart) {
      const prop = knob.dataset.knob ?? "volts";
      const k = KNOBS[prop];
      if (k) {
        this.editor.select({ type: "part", id: kp.id });
        this.editor.checkpoint();
        this.drag = { mode: "knob", id: kp.id, prop, start: Number(kp.props[prop] ?? k.start), sx: e.clientX, sy: e.clientY, moved: false };
        this.svg.setPointerCapture(e.pointerId);
        return;
      }
    }
    // While simulating, buttons are pressed and switches flipped with the mouse.
    if (this.sim && !this.wireStart) {
      const pid = target.closest<SVGGElement>("g.part")?.dataset.part;
      const pp = pid ? this.editor.part(pid) : undefined;
      if (pp && BUTTONS.has(pp.kind) && !target.classList.contains("pin-hit")) {
        this.drag = { mode: "press", id: pp.id };
        this.svg.setPointerCapture(e.pointerId);
        this.events.onPress(pp.id, true);
        return;
      }
      if (pp && CONTROLS[pp.kind] && !target.classList.contains("pin-hit") && !target.classList.contains("leg-hit")) {
        this.editor.select({ type: "part", id: pp.id });
        this.events.onControl(pp.id, e.clientX, e.clientY);
        return;
      }
      if (pp && TOGGLES.has(pp.kind) && !target.classList.contains("pin-hit")) {
        this.editor.setProp(pp.id, "on", pp.props.on === "1" ? "0" : "1");
        return;
      }
    }
    if (!this.wireStart && !e.altKey && this.startLegEdit(e, target)) return;
    // On a wire: drag its end, drag a bend, or grab the middle to add a bend.
    if (!this.wireStart && target.closest("g.wire") && this.startWireEdit(e, target)) return;
    const endpoint = target.classList.contains("wire-end") ? this.endpointFrom(target) : this.endpointUnder(e.clientX, e.clientY);

    if (endpoint) {
      if (!this.wireStart) {
        // Drag to another hole or pin, or click there.
        this.wireStart = endpoint;
        this.drag = { mode: "wire", from: endpoint, sx: e.clientX, sy: e.clientY, moved: false };
        this.svg.setPointerCapture(e.pointerId);
        this.events.onStatus("Drag or click to another hole or pin to finish the wire. Esc cancels.");
        this.drawPreview(this.toWorld(e.clientX, e.clientY));
      } else {
        const same = JSON.stringify(this.wireStart) === JSON.stringify(endpoint);
        if (!same) {
          this.editor.addWire(this.wireStart, endpoint, this.wireColor, this.curvyWires);
          this.events.onStatus("Wire added.");
        }
        this.cancelWire();
      }
      return;
    }
    if (this.wireStart) {
      this.cancelWire();
      return;
    }

    const partNode = target.closest<SVGGElement>("g.part");
    const id = partNode?.dataset.part;
    const p = id ? this.editor.part(id) : undefined;
    if (p) {
      this.editor.select({ type: "part", id: p.id });
      const w = this.toWorld(e.clientX, e.clientY);
      this.editor.checkpoint();
      this.drag = { mode: "move", id: p.id, dx: w.x - p.x, dy: w.y - p.y, moved: false, sx: e.clientX, sy: e.clientY };
      this.svg.setPointerCapture(e.pointerId);
      return;
    }
    const bbId = target.closest<SVGGElement>("g.breadboard")?.dataset.bb;
    const bb = bbId ? this.editor.breadboard(bbId) : undefined;
    if (bb) {
      this.editor.select({ type: "breadboard", id: bb.id });
      this.editor.checkpoint();
      this.drag = { mode: "board", id: bb.id, sx: e.clientX, sy: e.clientY, moved: false, start: this.carried(bb) };
      this.svg.setPointerCapture(e.pointerId);
      this.events.onStatus(`${this.editor.breadboardLabel(bb)} selected. Drag to move it with the parts on it; Delete removes it.`);
      return;
    }
    this.editor.select(null);
    this.startPan(e);
  }

  /** What moves with a breadboard: the parts plugged into it, and the bends
   *  of wires whose both ends move with it. */
  private carried(bb: BreadboardPlacement): { board: Point; parts: Map<string, Point>; bends: Map<string, Point[]> } {
    const parts = new Map<string, Point>();
    for (const [pin, hole] of Object.entries(this.editor.connections?.pinHoles ?? {})) {
      if (splitHole(hole).board !== bb.id) continue;
      const p = this.editor.part(pin.slice(0, pin.lastIndexOf(":")));
      if (p) parts.set(p.id, { x: p.x, y: p.y });
    }
    const moves = (e: Endpoint): boolean => (e.type === "hole" ? splitHole(e.hole).board === bb.id : parts.has(e.part));
    const bends = new Map<string, Point[]>();
    for (const w of this.editor.project.wires) {
      if (w.points?.length && moves(w.from) && moves(w.to)) bends.set(w.id, w.points.map((q) => ({ ...q })));
    }
    return { board: { x: bb.x, y: bb.y }, parts, bends };
  }

  /** Starts placing a breadboard picked in the Parts bin, as beginPlace does for parts. */
  beginPlaceBreadboard(kind: BreadboardKind, layout: BreadboardLayout, e: PointerEvent): void {
    const start = { x: e.clientX, y: e.clientY };
    let dragging = false;
    let ghost: SVGGElement | null = null;
    // Corner of the breadboard for the pointer at (x, y): centred, on the 0.1 inch grid.
    const corner = (w: Point): Point => ({ x: Math.round((w.x - layout.width / 2) / 10) * 10, y: Math.round((w.y - layout.height / 2) / 10) * 10 });
    const inside = (ev: PointerEvent): boolean => {
      const r = this.svg.getBoundingClientRect();
      return ev.clientX >= r.left && ev.clientX <= r.right && ev.clientY >= r.top && ev.clientY <= r.bottom;
    };
    const move = (ev: PointerEvent): void => {
      if (!dragging && Math.hypot(ev.clientX - start.x, ev.clientY - start.y) > 4) {
        dragging = true;
        ghost = this.drawBreadboard(layout, null);
        ghost.classList.add("ghost");
        this.overlay.appendChild(ghost);
        document.body.classList.add("placing");
      }
      if (ghost) {
        const c = corner(this.toWorld(ev.clientX, ev.clientY));
        ghost.setAttribute("transform", `translate(${c.x} ${c.y})`);
        ghost.style.display = inside(ev) ? "" : "none";
      }
    };
    const up = (ev: PointerEvent): void => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      document.body.classList.remove("placing");
      ghost?.remove();
      let at: Point | null = null;
      if (!dragging) at = corner(this.viewCentre());
      else if (inside(ev)) at = corner(this.toWorld(ev.clientX, ev.clientY));
      if (at) {
        const b = this.editor.addBreadboard(kind, at.x, at.y);
        if (b) this.events.onStatus(`${this.editor.breadboardLabel(b)} added. Drag it by its edge to move it; Delete removes it.`);
      }
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  /** Pointer down on a wire: drag its end, drag a bend, or add a new bend. */
  private startWireEdit(e: PointerEvent, target: Element): boolean {
    if (this.wireStart) return false;
    const node = target.closest<SVGGElement>("g.wire");
    const w = node?.dataset.wire ? this.editor.wire(node.dataset.wire) : undefined;
    if (!w) return false;
    const already = this.editor.selection?.type === "wire" && this.editor.selection.id === w.id;
    this.editor.select({ type: "wire", id: w.id });
    const base = { id: w.id, moved: false, sx: e.clientX, sy: e.clientY };
    const end = (target as SVGElement).dataset.end;
    if (end === "from" || end === "to") {
      this.drag = { mode: "end", end, ...base };
    } else {
      const bend = (target as SVGElement).dataset.bend;
      const points = (w.points ?? []).map((p) => ({ ...p }));
      let index: number;
      if (bend !== undefined && already) {
        index = Number(bend);
      } else {
        index = this.segmentAt(w, this.toWorld(e.clientX, e.clientY));
        points.splice(index, 0, this.toWorld(e.clientX, e.clientY));
      }
      this.drag = { mode: "bend", index, points, ...base };
    }
    this.editor.checkpoint();
    this.svg.setPointerCapture(e.pointerId);
    return true;
  }

  /** Pointer down on a bendable leg: drag its end, drag a bend, or add a bend. */
  private startLegEdit(e: PointerEvent, target: Element): boolean {
    const isEnd = target.classList.contains("pin-hit");
    if (!isEnd && !target.classList.contains("leg-hit") && !target.classList.contains("leg-bend")) return false;
    const ds = (target as SVGElement).dataset;
    const p = ds.part ? this.editor.part(ds.part) : undefined;
    const pin = ds.pin;
    const def = p ? this.editor.defs.get(p.kind) : undefined;
    if (!p || !def || !pin || !LEGS[p.kind]?.[pin]) return false;
    const all = legPoints(p.kind, pin, p.legs);
    const points = all.slice(1).map((q) => ({ ...q }));
    let index: number;
    if (isEnd) {
      index = points.length - 1;
    } else if (target.classList.contains("leg-bend")) {
      index = Number(ds.index);
    } else {
      // New bend where the leg was grabbed.
      const w = this.toWorld(e.clientX, e.clientY);
      const at = toLocalPoint(p, def, w.x, w.y);
      let best = 0;
      let bestD = Infinity;
      for (let i = 0; i < all.length - 1; i++) {
        const a = all[i] as Point;
        const b = all[i + 1] as Point;
        const dx = b.x - a.x;
        const dy = b.y - a.y;
        const t = Math.max(0, Math.min(1, ((at.x - a.x) * dx + (at.y - a.y) * dy) / (dx * dx + dy * dy || 1)));
        const dist = Math.hypot(a.x + t * dx - at.x, a.y + t * dy - at.y);
        if (dist < bestD) {
          bestD = dist;
          best = i;
        }
      }
      points.splice(best, 0, at);
      index = best;
    }
    this.editor.select({ type: "part", id: p.id });
    this.editor.checkpoint();
    this.drag = { mode: "leg", id: p.id, pin, index, points, isEnd, moved: false, sx: e.clientX, sy: e.clientY };
    this.svg.setPointerCapture(e.pointerId);
    return true;
  }

  private dragLeg(d: Extract<Drag, { mode: "leg" }>, e: PointerEvent): void {
    const p = this.editor.part(d.id);
    const def = p ? this.editor.defs.get(p.kind) : undefined;
    if (!p || !def) return;
    let w = this.toWorld(e.clientX, e.clientY);
    if (d.isEnd) {
      // The end drops into the nearest hole when close enough.
      let best: Hole | null = null;
      let bestD = LEG_SNAP;
      for (const h of this.board?.holes ?? []) {
        const dist = Math.hypot(h.x - w.x, h.y - w.y);
        if (dist < bestD) {
          bestD = dist;
          best = h;
        }
      }
      if (best) w = { x: best.x, y: best.y };
      const i = best ? this.holeById.get(best.id) : undefined;
      this.setTarget(i === undefined ? null : (this.holeNodes[i] ?? null));
    }
    const local = toLocalPoint(p, def, w.x, w.y);
    d.points[d.index] = d.isEnd ? local : { x: Math.round(local.x * 2) / 2, y: Math.round(local.y * 2) / 2 };
    this.editor.setLegs(p.id, d.pin, d.points.map((q) => ({ ...q })), false);
  }

  /** Marks the hole or pin a wire or leg would connect to. */
  private setTarget(node: Element | null): void {
    if (node === this.target) return;
    this.target?.classList.remove("target");
    this.target = node;
    node?.classList.add("target");
  }

  private endpointNode(ep: Endpoint | null): Element | null {
    if (!ep) return null;
    if (ep.type === "hole") {
      const i = this.holeById.get(ep.hole);
      return i === undefined ? null : (this.holeNodes[i] ?? null);
    }
    return this.partsLayer.querySelector(`circle.pin-hit[data-part="${CSS.escape(ep.part)}"][data-pin="${CSS.escape(ep.pin)}"]`);
  }

  /** Which gap between bend points is nearest to `at` (0 = before the first bend). */
  private segmentAt(w: Wire, at: Point): number {
    const a = this.endpointPos(w.from);
    const b = this.endpointPos(w.to);
    if (!a || !b) return 0;
    const pts = [a, ...(w.points ?? []), b];
    let best = 0;
    let bestD = Infinity;
    for (let i = 0; i < pts.length - 1; i++) {
      const p = pts[i] as Point;
      const q = pts[i + 1] as Point;
      const dx = q.x - p.x;
      const dy = q.y - p.y;
      const len2 = dx * dx + dy * dy || 1;
      const t = Math.max(0, Math.min(1, ((at.x - p.x) * dx + (at.y - p.y) * dy) / len2));
      const d = Math.hypot(p.x + t * dx - at.x, p.y + t * dy - at.y);
      if (d < bestD) {
        bestD = d;
        best = i;
      }
    }
    return best;
  }

  /** Double-click on a bend removes it. */
  private onDoubleClick(e: MouseEvent): void {
    const target = e.target as SVGElement;
    if (target.classList.contains("leg-bend")) {
      const ds = target.dataset;
      const p = ds.part ? this.editor.part(ds.part) : undefined;
      if (p && ds.pin) {
        const pts = legPoints(p.kind, ds.pin, p.legs).slice(1);
        pts.splice(Number(ds.index), 1);
        this.editor.checkpoint();
        this.editor.setLegs(p.id, ds.pin, pts, false);
        this.editor.endMove();
        this.events.onStatus("Leg bend removed.");
      }
      return;
    }
    const partNode = target.closest<SVGGElement>("g.part");
    const dp = partNode?.dataset.part ? this.editor.part(partNode.dataset.part) : undefined;
    if (dp && DIALOGS.has(dp.kind)) {
      this.events.onPartDialog(dp.id);
      return;
    }
    const node = target.closest<SVGGElement>("g.wire");
    const w = node?.dataset.wire ? this.editor.wire(node.dataset.wire) : undefined;
    const bend = target.dataset.bend;
    if (!w || bend === undefined) return;
    const points = (w.points ?? []).filter((_, i) => i !== Number(bend));
    this.editor.setWirePoints(w.id, points);
    this.events.onStatus("Bend removed.");
  }

  private startPan(e: PointerEvent): void {
    this.drag = { mode: "pan", x: e.clientX, y: e.clientY, panX: this.panX, panY: this.panY };
    this.svg.setPointerCapture(e.pointerId);
    this.svg.classList.add("panning");
  }

  private onPointerMove(e: PointerEvent): void {
    const at = this.toWorld(e.clientX, e.clientY);
    this.events.onPointer(at.x / 100, at.y / 100);
    if (this.wireStart) {
      this.drawPreview(at);
      const ep = this.endpointUnder(e.clientX, e.clientY);
      const same = ep && JSON.stringify(ep) === JSON.stringify(this.wireStart);
      this.setTarget(same ? null : this.endpointNode(ep));
    } else if (this.drag?.mode === "end" && this.drag.moved) {
      this.setTarget(this.endpointNode(this.endpointUnder(e.clientX, e.clientY)));
    }
    const d = this.drag;
    if (!d || d.mode === "press") return;
    if (d.mode === "knob") {
      const k = KNOBS[d.prop];
      if (!k) return;
      // Drag up or to the right to turn the knob up.
      const px = e.clientX - d.sx - (e.clientY - d.sy);
      const v = k.clamp(d.start + px * k.perPx);
      d.moved = true;
      this.editor.setProp(d.id, d.prop, String(v), false);
      this.events.onStatus(`${k.title}: ${k.show(v)}`);
      return;
    }
    if (d.mode === "wire") {
      if (Math.hypot(e.clientX - d.sx, e.clientY - d.sy) > 4) d.moved = true;
      return;
    }
    if (d.mode === "pan") {
      this.panX = d.panX + e.clientX - d.x;
      this.panY = d.panY + e.clientY - d.y;
      this.apply();
      return;
    }
    if (!d.moved && Math.hypot(e.clientX - d.sx, e.clientY - d.sy) < 3) return;
    d.moved = true;
    if (d.mode === "bend") {
      this.dragBend(d, e);
      return;
    }
    if (d.mode === "leg") {
      this.dragLeg(d, e);
      return;
    }
    if (d.mode === "end") {
      this.dragEnd(d.id, d.end, this.toWorld(e.clientX, e.clientY));
      return;
    }
    if (d.mode === "board") {
      // Whole 0.1 inch steps, so the holes stay on the grid of the others.
      const dx = Math.round((e.clientX - d.sx) / this.zoom / 10) * 10;
      const dy = Math.round((e.clientY - d.sy) / this.zoom / 10) * 10;
      const b = this.editor.breadboard(d.id);
      if (b && (b.x !== d.start.board.x + dx || b.y !== d.start.board.y + dy)) this.editor.moveBreadboard(d.id, dx, dy, d.start);
      return;
    }
    const p = this.editor.part(d.id);
    const def = p ? this.editor.defs.get(p.kind) : undefined;
    if (!p || !def) return;
    const w = this.toWorld(e.clientX, e.clientY);
    const s = this.snap(def, p, w.x - d.dx, w.y - d.dy);
    if (s.x !== p.x || s.y !== p.y) this.editor.movePart(p.id, s.x, s.y);
  }

  private onPointerUp(e: PointerEvent): void {
    const d = this.drag;
    if (!d) return;
    this.drag = null;
    if (this.svg.hasPointerCapture(e.pointerId)) this.svg.releasePointerCapture(e.pointerId);
    this.svg.classList.remove("panning");
    this.setTarget(null);
    if (d.mode === "knob") {
      if (d.moved) this.editor.endMove();
      else this.editor.dropCheckpoint();
      return;
    }
    if (d.mode === "leg") {
      if (d.moved) {
        this.editor.endMove();
        this.events.onStatus(d.isEnd ? "Leg moved. Drag the middle of a leg to bend it." : "Leg bent. Double-click a bend to remove it.");
      } else {
        this.editor.dropCheckpoint();
        if (d.isEnd) {
          // A click on a leg end starts a wire, as on any pin.
          this.wireStart = { type: "pin", part: d.id, pin: d.pin };
          this.events.onStatus("Click another hole or pin to finish the wire. Esc cancels.");
          this.drawPreview(this.toWorld(e.clientX, e.clientY));
        }
      }
      return;
    }
    if (d.mode === "press") {
      this.events.onPress(d.id, false);
      return;
    }
    if (d.mode === "wire") {
      if (!d.moved) return; // a click: keep going, finish with a second click
      const ep = this.endpointUnder(e.clientX, e.clientY);
      if (ep && JSON.stringify(ep) !== JSON.stringify(d.from)) {
        this.editor.addWire(d.from, ep, this.wireColor, this.curvyWires);
        this.events.onStatus("Wire added.");
      } else {
        this.events.onStatus("Wire cancelled: drop it on a hole or a pin.");
      }
      this.cancelWire();
      return;
    }
    if (d.mode === "move" || d.mode === "board") {
      if (d.moved) this.editor.endMove();
      else this.editor.dropCheckpoint();
    } else if (d.mode === "bend") {
      if (d.moved) this.editor.endMove();
      else this.editor.dropCheckpoint();
    } else if (d.mode === "end") {
      this.overlay.querySelector(".wire-preview")?.remove();
      const ep = d.moved ? this.endpointUnder(e.clientX, e.clientY) : null;
      this.editor.dropCheckpoint();
      if (ep) {
        this.editor.setWireEnd(d.id, d.end, ep);
        this.events.onStatus("Wire end moved.");
      } else {
        this.render();
        if (d.moved) this.events.onStatus("Drop a wire end on a hole or a pin.");
      }
    }
  }

  private dragBend(d: Extract<Drag, { mode: "bend" }>, e: PointerEvent): void {
    const w = this.editor.wire(d.id);
    const a = w ? this.endpointPos(w.from) : null;
    const b = w ? this.endpointPos(w.to) : null;
    if (!w || !a || !b) return;
    let at = this.toWorld(e.clientX, e.clientY);
    if (e.shiftKey) {
      // Right angle: line the bend up with its neighbours.
      const prev = d.points[d.index - 1] ?? a;
      const next = d.points[d.index + 1] ?? b;
      const c1 = { x: prev.x, y: next.y };
      const c2 = { x: next.x, y: prev.y };
      at = Math.hypot(c1.x - at.x, c1.y - at.y) <= Math.hypot(c2.x - at.x, c2.y - at.y) ? c1 : c2;
    } else {
      at = { x: Math.round(at.x * 2) / 2, y: Math.round(at.y * 2) / 2 };
    }
    d.points[d.index] = at;
    this.editor.setWirePoints(d.id, d.points.map((p) => ({ ...p })), false);
  }

  /** Shows a wire end following the pointer while it is dragged. */
  private dragEnd(id: string, end: "from" | "to", at: Point): void {
    const w = this.editor.wire(id);
    if (!w) return;
    const fixed = this.endpointPos(end === "from" ? w.to : w.from);
    if (!fixed) return;
    const pts = [...(w.points ?? [])];
    const all = end === "from" ? [at, ...pts, fixed] : [fixed, ...pts, at];
    const node = this.wiresLayer.querySelector<SVGGElement>(`g.wire[data-wire="${CSS.escape(id)}"]`);
    if (node) {
      node.style.opacity = "0.25";
      node.style.pointerEvents = "none";
    }
    this.overlay.querySelector(".wire-preview")?.remove();
    this.overlay.appendChild(el("path", { d: this.wirePath(all, w.curved), class: "wire-preview", stroke: w.color }));
  }

  private onWheel(e: WheelEvent): void {
    e.preventDefault();
    const knob = (e.target as Element).closest<SVGGElement>(".supply-knob");
    const kp = knob ? this.editor.part((e.target as Element).closest<SVGGElement>("g.part")?.dataset.part ?? "") : undefined;
    const kd = knob ? KNOBS[knob.dataset.knob ?? ""] : undefined;
    if (kp && kd && knob) {
      const prop = knob.dataset.knob ?? "";
      const v = kd.clamp(Number(kp.props[prop] ?? kd.start) + (e.deltaY < 0 ? kd.wheel : -kd.wheel));
      this.editor.setProp(kp.id, prop, String(v));
      this.events.onStatus(`${kd.title}: ${kd.show(v)}`);
      return;
    }
    if (this.sim) {
      const pid = (e.target as Element).closest<SVGGElement>("g.part")?.dataset.part;
      const pp = pid ? this.editor.part(pid) : undefined;
      const c = pp ? CONTROLS[pp.kind] : undefined;
      if (pp && c) {
        const cur = Number(pp.props[c.prop] ?? String(c.start));
        const next = Math.max(c.min, Math.min(c.max, cur + (e.deltaY < 0 ? 5 : -5)));
        this.editor.setProp(pp.id, c.prop, String(next));
        this.events.onStatus(`${this.editor.label(pp)}: ${c.value(next)}`);
        return;
      }
    }
    const r = this.svg.getBoundingClientRect();
    this.zoomAround(e.clientX - r.left, e.clientY - r.top, Math.exp(-e.deltaY * 0.0015));
  }

  // ---------- Wires in progress ----------

  private drawPreview(to: Point): void {
    this.overlay.querySelector(".wire-preview")?.remove();
    const a = this.wireStart ? this.endpointPos(this.wireStart) : null;
    if (!a) return;
    const path = el("path", { d: this.wirePath([a, to], this.curvyWires), class: "wire-preview", stroke: this.wireColor });
    this.overlay.appendChild(path);
  }

  cancelWire(): boolean {
    const had = this.wireStart !== null;
    this.wireStart = null;
    this.setTarget(null);
    this.overlay.querySelector(".wire-preview")?.remove();
    return had;
  }

  // ---------- Hover: show what is connected ----------

  private onHover(e: PointerEvent): void {
    if (this.drag?.mode === "pan") return;
    const endpoint = this.endpointFrom(e.target);
    if (!endpoint) {
      this.clearLit();
      return;
    }
    this.clearLit();
    const conn = this.editor.connections;
    let strip: number | undefined;
    let pinKey: string | undefined;
    let title = "";
    if (endpoint.type === "hole") {
      const i = this.holeById.get(endpoint.hole);
      strip = i === undefined ? undefined : this.board?.holes[i]?.strip;
      title = `Hole ${this.holeText(endpoint.hole)}`;
    } else {
      pinKey = `${endpoint.part}:${endpoint.pin}`;
      const p = this.editor.part(endpoint.part);
      const pdef = p ? this.editor.defs.get(p.kind) : undefined;
      const full = pdef ? pinTitle(pdef, endpoint.pin) : "";
      const short = endpoint.pin.replace(/\.\d+$/, "");
      title = `${p ? this.editor.label(p) : endpoint.part} pin ${short}${full && full !== short ? `: ${full}` : ""}`;
      const hole = conn?.pinHoles[pinKey];
      if (hole) title += ` (in hole ${this.holeText(hole)})`;
    }
    const net = conn?.nets.find((n) => (pinKey ? n.pins.includes(pinKey) : strip !== undefined && n.strips.includes(strip)));
    const strips = net ? net.strips : strip !== undefined ? [strip] : [];
    for (const s of strips) {
      for (const i of this.stripHoles[s] ?? []) {
        const n = this.holeNodes[i];
        if (n) {
          n.classList.add("lit");
          this.lit.push(n);
        }
      }
    }
    const others: string[] = [];
    for (const k of net?.pins ?? []) {
      const [partId, pin] = k.split(":");
      const node = this.partsLayer.querySelector(`circle.pin-hit[data-part="${partId}"][data-pin="${CSS.escape(pin ?? "")}"]`);
      if (node) {
        node.classList.add("lit");
        this.lit.push(node);
      }
      if (k !== pinKey) {
        const p = partId ? this.editor.part(partId) : undefined;
        others.push(`${p ? this.editor.label(p) : partId} ${(pin ?? "").replace(/\.\d+$/, "")}`);
      }
    }
    (e.target as Element).classList.add("hover");
    this.lit.push(e.target as Element);
    const v = this.voltageAt(endpoint);
    if (v !== null) title += ` = ${fmtV(v)}`;
    this.events.onHover(others.length ? `${title} · connected to ${others.join(", ")}` : title);
  }

  private clearLit(): void {
    for (const n of this.lit) n.classList.remove("lit", "hover");
    this.lit = [];
    this.events.onHover("");
  }
}

/** A mirrored part would show its writing back to front. Each text is
 *  mirrored again about its own centre, so it reads normally in place. */
function unmirrorText(node: SVGGElement, h: boolean, v: boolean): void {
  for (const t of node.querySelectorAll<SVGTextElement>(".part-body text")) {
    let box: DOMRect;
    try {
      box = t.getBBox();
    } catch {
      continue;
    }
    if (!box.width && !box.height) continue;
    // Centre of the text in its parent's coordinates (after its own rotate).
    const m = t.transform.baseVal.consolidate()?.matrix;
    const cx0 = box.x + box.width / 2;
    const cy0 = box.y + box.height / 2;
    const cx = m ? m.a * cx0 + m.c * cy0 + m.e : cx0;
    const cy = m ? m.b * cx0 + m.d * cy0 + m.f : cy0;
    const own = t.getAttribute("transform") ?? "";
    t.setAttribute("transform", `translate(${cx} ${cy}) scale(${h ? -1 : 1} ${v ? -1 : 1}) translate(${-cx} ${-cy}) ${own}`.trim());
  }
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

/** Writes the computed look of each shape in `from` onto the same shape in `to`. */
const NOT_EXPORTED = ".pin-hit, .leg-hit, .leg-bend, .part-outline, .pin-ok, .pin-free, .wire-bend";

function inlineStyles(from: Element, to: Element): void {
  if (from.matches(NOT_EXPORTED)) {
    to.setAttribute("data-drop", "1");
    return;
  }
  const cs = getComputedStyle(from);
  const style = STYLE_PROPS.map((k) => `${k}:${cs.getPropertyValue(k)}`).join(";");
  to.setAttribute("style", style);
  to.removeAttribute("class");
  const a = from.children;
  const b = to.children;
  for (let i = 0; i < a.length && i < b.length; i++) {
    const fa = a[i];
    const tb = b[i];
    if (fa && tb) inlineStyles(fa, tb);
  }
}
