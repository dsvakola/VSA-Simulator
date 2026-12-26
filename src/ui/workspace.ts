// The workspace: breadboards, parts and wires on a zoomable drawing.
//  - Drag parts in from the Parts bin; the holes their legs will use light up.
//  - Click to select. Shift+click, or a box drawn on the empty area, selects several.
//  - Drag from a hole, a pin or a part's leg to another one to draw a wire (or
//    click one, then the other). A hole or a board's pin takes one wire only.
//  - Drag the middle of a wire to bend it (Shift: right angle), double-click to
//    add or remove a bend, drag its end to plug it in somewhere else.
//  - Alt+drag the end of a leg to stretch it, the middle to bend it.
//  - Double-click a part, or press F2, to write a label beside it.
//  - The wheel zooms; Space+drag, the middle or the right button move the view.
//  - Point at a hole or pin to light up everything connected to it.
import {
  PROGRAM_BOARDS,
  holeName,
  splitHole,
  type BreadboardKind,
  type BreadboardLayout,
  type BreadboardPlacement,
  type Endpoint,
  type Hole,
  type PartDef,
  type PlacedPart,
  type SimResult,
} from "../api";
import { BREADBOARD_NAMES, PLACED_FLIPPED, connectedPins, type Carried, type Clip, type Editor, type Item } from "../editor";
import { partBounds, partCentre, pinWorld, toLocalPoint, type Point } from "../geometry";
import { CONTROLS } from "./control";
import { pinTitle } from "./names";
import { LEGS, legPoints, legTo, legsAreNormal, withLegs } from "./legs";
import { drawPart } from "./parts";
import { el, pictureOf, setAttr, unmirrorText } from "./svg";
import { TagView, hasTag, nextTagColor, tagAt, tagBox, tagColor, tagExtent, tagOffset, tagSize, textWidth } from "./tags";
import { PartView, WireView, drawBreadboard } from "./views";
import { BLACK_WIRE, RED_WIRE, colorName, crossesBox, nearestSegment, polarity, wirePath } from "./wires";

const MIN_ZOOM = 0.3;
const MAX_ZOOM = 12;
/** How far a part is moved to reach the nearest place where its pins fit. */
const SNAP_REACH = 32;
/** How close (in 0.01 inch) a dragged leg end must come to a hole to drop into it. */
const LEG_SNAP = 6;
/** A pin within this distance (0.35 of the hole pitch) of a hole's centre sits
 *  in it, nearest hole first. The same as HOLE_REACH in vra-core's netlist. */
const HOLE_REACH = 3.5;
/** Holes sit 0.04 inch past the 0.1 inch grid lines (as Rust lays them out),
 *  on every breadboard, since breadboards move in whole 0.1 inch steps. */
const HOLE_OFFSET = 4;
const PITCH = 10;
/** Free space beside a breadboard with nothing on it: an Arduino Uno and a gap. */
const ROOM = { width: 310, height: 240 };

export interface WorkspaceEvents {
  onHover: (text: string) => void;
  onZoom: (percent: number) => void;
  /** What the student is doing, for the status bar; `warn` marks a likely mistake. */
  onStatus: (text: string, warn?: boolean) => void;
  /** Right-click on the workspace; the selection is already updated. `onTag`
   *  tells that it was on the label of the selected part. */
  onContextMenu: (clientX: number, clientY: number, onTag: boolean) => void;
  /** A push button pressed or released while the simulation runs. */
  onPress: (partId: string, down: boolean) => void;
  /** Pointer position on the workspace, in inches. */
  onPointer: (x: number, y: number) => void;
  /** Click on an LDR, thermistor or potentiometer while simulating. */
  /** The slider of an adjustable part is wanted; `at` is the part's place on the screen. */
  onControl: (partId: string, at: DOMRect) => void;
  /** Double-click on a part that has a properties dialog (the DC supply). */
  onPartDialog: (partId: string) => void;
  /** Double-click on a board that runs a program. */
  onOpenCode: (partId: string) => void;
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
const fmtA = (a: number): string => (Math.abs(a) >= 1 ? `${a.toFixed(2)} A` : `${(a * 1000).toFixed(Math.abs(a) < 0.1 ? 1 : 0)} mA`);
const sameEndpoint = (a: Endpoint, b: Endpoint): boolean => JSON.stringify(a) === JSON.stringify(b);
const plural = (n: number, word: string): string => `${n} ${word}${n === 1 ? "" : "s"}`;
/** A pin's name without the number that tells pins of the same name apart (GND.2). */
const shortPin = (pin: string): string => pin.replace(/\.\d+$/, "").replace(/^-$/, "−");

type Turn = Pick<PlacedPart, "rotation" | "flipH" | "flipV" | "legs">;
interface Box {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}
const overlap = (a: Box, b: Box, gap = 0): boolean => a.minX < b.maxX + gap && b.minX < a.maxX + gap && a.minY < b.maxY + gap && b.minY < a.maxY + gap;
const joinBoxes = (list: Box[]): Box | null =>
  list.length
    ? {
        minX: Math.min(...list.map((b) => b.minX)),
        minY: Math.min(...list.map((b) => b.minY)),
        maxX: Math.max(...list.map((b) => b.maxX)),
        maxY: Math.max(...list.map((b) => b.maxY)),
      }
    : null;

/** What is being moved: its own holes count as free. */
interface Moving {
  parts: Set<string>;
  wires: Set<string>;
}
const NOTHING: Moving = { parts: new Set(), wires: new Set() };

/** Where the end of a wire can go. */
interface Fit {
  /** The place itself, or a free hole joined to it; null if there is none. */
  to: Endpoint | null;
  /** Why it is not the place that was asked for. */
  note: string;
}

/** Where a drag began: on the screen, and on the workspace. */
interface Start {
  sx: number;
  sy: number;
  from: Point;
  moved: boolean;
}

type Drag = Start &
  (
    | { mode: "pan"; panX: number; panY: number; menu: "" | "item" | "tag" }
    | { mode: "band"; base: Item[] }
    | { mode: "move"; what: Carried; part: string | null; only: Item | null; at: Point; good: Point; taken: string }
    | { mode: "bend"; id: string; index: number; points: Point[] }
    | { mode: "end"; id: string; end: "from" | "to" }
    | { mode: "wire"; start: Endpoint; note: string }
    | { mode: "tag"; id: string; at: Point }
    | { mode: "press"; id: string }
    | { mode: "knob"; id: string; prop: string; start: number }
    | { mode: "leg"; id: string; pin: string; index: number; points: Point[]; isEnd: boolean; off: Point; taken: string }
  );

/** A breadboard with its layout, as placed on the workspace. */
export interface PlacedBreadboard {
  placement: BreadboardPlacement;
  layout: BreadboardLayout;
}

export class Workspace {
  private readonly svg: SVGSVGElement;
  private readonly world = el("g");
  private readonly bbLayer = el("g");
  private readonly partsLayer = el("g");
  private readonly wiresLayer = el("g");
  private readonly tagsLayer = el("g", { class: "tags" });
  private readonly overlay = el("g", { class: "overlay" });
  private readonly grid: SVGPatternElement;

  // The breadboards and their holes, in workspace places. Strips are numbered
  // one breadboard after another in list order, as in the Rust netlist.
  private boards: PlacedBreadboard[] = [];
  private boardShape = "";
  private boardNodes = new Map<string, SVGGElement>();
  private holes: Hole[] = [];
  private holeNodes: SVGCircleElement[] = [];
  private stripNodes: SVGRectElement[] = [];
  private stripHoles: number[][] = [];
  private holeIndex = new Map<string, number>();
  /** Hole numbers by 0.1 inch square, to find the hole at a place quickly. */
  private cells = new Map<string, number[]>();
  /** What is plugged into each hole. */
  private used = new Map<string, Array<{ part: string; pin: string } | { wire: string }>>();
  private usedKey = "";
  /** The wires at each hole and each pin of a board: there is room for one. */
  private wired = new Map<string, string[]>();

  private parts = new Map<string, PartView>();
  private wires = new Map<string, WireView>();
  private tags = new Map<string, TagView>();
  /** The box in which a label is being written. */
  private writing: { input: HTMLInputElement; done: (keep: boolean) => void } | null = null;

  private zoom = 1;
  private panX = 0;
  private panY = 0;
  /** The view shows the whole circuit and keeps doing so when its size changes. */
  private autoFit = true;
  private drag: Drag | null = null;
  /** The last pointer event of a drag, to go on with while the view scrolls. */
  private last: PointerEvent | null = null;
  private scroller = 0;
  private space = false;
  /** Hole or pin clicked as the first end of a wire. */
  private armed: Endpoint | null = null;
  private pointer: Point | null = null;
  private hovered = "";
  private lit: Element[] = [];
  /** Pins of the parts being dragged that are over a hole. */
  private landing: { parts: Set<string>; pins: Set<string> } | null = null;
  private stopPlacing: (() => void) | null = null;
  private clip: Clip | null = null;
  /** Where the wheel gesture in progress began to scroll or zoom. */
  private wheel: { mouse: boolean; at: number } = { mouse: true, at: 0 };

  wireColor = "#1e6fd9";
  /** Wires from + are red and wires from − are black, whatever colour is chosen. */
  autoWireColors = true;
  /** New wires start as smooth curves instead of straight lines. */
  curvyWires = false;
  /** Parts snap to the 0.1 inch grid and into holes. Off: they move freely. */
  alignToGrid = true;
  /** Latest simulation result while running, else null. */
  sim: SimResult | null = null;
  pressed = new Set<string>();

  constructor(
    private readonly host: HTMLElement,
    private readonly editor: Editor,
    private readonly events: WorkspaceEvents,
  ) {
    this.svg = el("svg", { class: "workspace-svg", role: "img", "aria-label": "Circuit workspace" });
    // Grid of 0.1 inch lines with a stronger line every inch.
    const defs = el("defs");
    this.grid = el("pattern", { id: "ws-grid", width: 100, height: 100, patternUnits: "userSpaceOnUse" });
    let minor = "";
    for (let i = 10; i < 100; i += 10) minor += `M${i} 0V100M0 ${i}H100`;
    this.grid.append(el("path", { d: minor, class: "grid-minor" }), el("path", { d: "M0 0V100M0 0H100", class: "grid-major" }));
    defs.appendChild(this.grid);
    this.world.append(this.bbLayer, this.partsLayer, this.wiresLayer, this.tagsLayer, this.overlay);
    this.svg.append(defs, el("rect", { width: "100%", height: "100%", fill: "url(#ws-grid)", class: "grid-rect" }), this.world);
    host.appendChild(this.svg);

    this.svg.addEventListener("wheel", (e) => this.onWheel(e), { passive: false });
    this.svg.addEventListener("pointerdown", (e) => this.onPointerDown(e));
    this.svg.addEventListener("pointermove", (e) => this.onPointerMove(e));
    this.svg.addEventListener("pointerup", (e) => this.onPointerUp(e));
    this.svg.addEventListener("pointercancel", (e) => this.onPointerUp(e));
    this.svg.addEventListener("pointerleave", () => {
      this.pointer = null;
      if (!this.drag) this.hover(null, null);
    });
    this.svg.addEventListener("dblclick", (e) => this.onDoubleClick(e));
    this.svg.addEventListener("contextmenu", (e) => e.preventDefault());
    let shown = false;
    new ResizeObserver(() => {
      const r = this.svg.getBoundingClientRect();
      const now = r.width > 0 && r.height > 0;
      if (now && this.autoFit) this.fit();
      // Selection outlines are measured from the drawing, so not while it is hidden.
      if (now && !shown) this.render();
      shown = now;
    }).observe(host);
  }

  // ---------- Breadboards ----------

  /** Shows the breadboards. Moving one only shifts its drawing; a change of
   *  size or number draws them again. */
  setBreadboards(list: PlacedBreadboard[]): void {
    this.boards = list;
    const shape = list.map((b) => `${b.placement.id}:${b.placement.kind}`).join(",");
    if (shape !== this.boardShape) {
      this.boardShape = shape;
      this.boardNodes.clear();
      this.holeNodes = [];
      this.stripNodes = [];
      this.usedKey = "";
      const nodes = list.map(({ placement, layout }) => {
        const d = drawBreadboard(layout, placement.id);
        this.boardNodes.set(placement.id, d.node);
        this.holeNodes.push(...d.holes);
        this.stripNodes.push(...d.strips);
        return d.node;
      });
      this.bbLayer.replaceChildren(...nodes);
    }
    this.holes = [];
    let strips = 0;
    for (const { placement: p, layout } of list) {
      const node = this.boardNodes.get(p.id);
      if (node) setAttr(node, "transform", `translate(${p.x} ${p.y})`);
      for (const h of layout.holes) this.holes.push({ id: holeName(p.id, h.id), x: h.x + p.x, y: h.y + p.y, strip: h.strip + strips });
      strips += layout.stripCount;
    }
    this.holeIndex.clear();
    this.cells.clear();
    this.stripHoles = Array.from({ length: strips }, () => []);
    this.holes.forEach((h, i) => {
      this.holeIndex.set(h.id, i);
      this.stripHoles[h.strip]?.push(i);
      const cell = `${Math.floor(h.x / PITCH)},${Math.floor(h.y / PITCH)}`;
      const at = this.cells.get(cell);
      if (at) at.push(i);
      else this.cells.set(cell, [i]);
    });
  }

  private boardBox(b: PlacedBreadboard): Box {
    const { x, y } = b.placement;
    return { minX: x, minY: y, maxX: x + b.layout.width, maxY: y + b.layout.height };
  }

  private hole(id: string): Hole | null {
    const i = this.holeIndex.get(id);
    return i === undefined ? null : (this.holes[i] ?? null);
  }

  /** The hole nearest to a place, no further than `reach`. */
  private holeNear(at: Point, reach = HOLE_REACH): Hole | null {
    let best: Hole | null = null;
    let bestD = reach;
    const cx = Math.floor(at.x / PITCH);
    const cy = Math.floor(at.y / PITCH);
    for (let i = cx - 1; i <= cx + 1; i++) {
      for (let j = cy - 1; j <= cy + 1; j++) {
        for (const k of this.cells.get(`${i},${j}`) ?? []) {
          const h = this.holes[k];
          const d = h ? Math.hypot(h.x - at.x, h.y - at.y) : Infinity;
          if (h && d <= bestD) {
            bestD = d;
            best = h;
          }
        }
      }
    }
    return best;
  }

  /** How a hole is named to students: "a12", or "a12 on Half breadboard 2"
   *  when there is more than one breadboard. */
  private holeText(name: string): string {
    const { board, hole } = splitHole(name);
    if (this.editor.project.breadboards.length < 2) return hole;
    const b = this.editor.breadboard(board);
    return b ? `${hole} on ${this.editor.breadboardLabel(b)}` : hole;
  }

  // ---------- Drawing ----------

  /** Brings the drawing up to date. Only what changed is drawn again. */
  render(): void {
    const ed = this.editor;
    const connected = connectedPins(ed.connections, ed.project.wires);
    if (this.landing) {
      for (const k of connected) if (this.landing.parts.has(k.slice(0, k.lastIndexOf(":")))) connected.delete(k);
      for (const k of this.landing.pins) connected.add(k);
    }
    const parts = new Set<string>();
    let next: ChildNode | null = this.partsLayer.firstChild;
    for (const p of ed.project.parts) {
      const def = ed.defs.get(p.kind);
      if (!def) continue;
      parts.add(p.id);
      let v = this.parts.get(p.id);
      if (!v || v.def !== def) {
        if (v && next === v.node) next = v.node.nextSibling;
        v?.node.remove();
        v = new PartView(p.id, def);
        this.parts.set(p.id, v);
      }
      if (next === v.node) next = next.nextSibling;
      else this.partsLayer.insertBefore(v.node, next);
      v.update(p, {
        label: ed.label(p),
        selected: ed.isSelected("part", p.id),
        grips: ed.selected.length === 1 && ed.isSelected("part", p.id) && p.props.locked !== "1",
        connected,
        running: this.sim !== null,
        state: this.sim?.parts[p.id],
        pressed: this.pressed.has(p.id),
        clickable: BUTTONS.has(p.kind) || TOGGLES.has(p.kind) || p.kind in CONTROLS,
      });
    }
    for (const [id, v] of this.parts) {
      if (parts.has(id)) continue;
      v.node.remove();
      this.parts.delete(id);
    }
    const wires = new Set<string>();
    for (const w of ed.project.wires) {
      const a = this.endpointPos(w.from);
      const b = this.endpointPos(w.to);
      if (!a || !b) continue;
      wires.add(w.id);
      let v = this.wires.get(w.id);
      if (!v) {
        v = new WireView(w.id);
        this.wires.set(w.id, v);
        this.wiresLayer.appendChild(v.node);
      }
      v.update(w, a, b, ed.isSelected("wire", w.id));
    }
    for (const [id, v] of this.wires) {
      if (wires.has(id)) continue;
      v.node.remove();
      this.wires.delete(id);
    }
    this.drawTags();
    for (const [id, g] of this.boardNodes) g.classList.toggle("selected", ed.isSelected("breadboard", id));
    this.markUsedHoles();
  }

  /** The workspace place of a hole or pin. */
  private endpointPos(e: Endpoint): Point | null {
    if (e.type === "hole") {
      const h = this.hole(e.hole);
      return h ? { x: h.x, y: h.y } : null;
    }
    const p = this.editor.part(e.part);
    const def = p ? this.editor.defs.get(p.kind) : undefined;
    return p && def ? pinWorld(p, def, e.pin) : null;
  }

  /** Holes with a leg or wire in them are green, and the holes joined to them
   *  inside the breadboard are light green. */
  private markUsedHoles(): void {
    const used: typeof this.used = new Map();
    const add = (hole: string, by: { part: string; pin: string } | { wire: string }): void => {
      const list = used.get(hole);
      if (list) list.push(by);
      else used.set(hole, [by]);
    };
    for (const [key, hole] of Object.entries(this.editor.connections?.pinHoles ?? {})) {
      const i = key.lastIndexOf(":");
      add(hole, { part: key.slice(0, i), pin: key.slice(i + 1) });
    }
    this.wired.clear();
    for (const w of this.editor.project.wires) {
      for (const e of [w.from, w.to]) {
        if (e.type === "hole") add(e.hole, { wire: w.id });
        const spot = this.spotOf(e);
        if (spot) this.wired.set(spot, [...(this.wired.get(spot) ?? []), w.id]);
      }
    }
    this.used = used;
    const key = [...used.keys()].sort().join(" ");
    if (key === this.usedKey) return;
    this.usedKey = key;
    for (const n of this.holeNodes) n.classList.remove("used", "strip-used");
    for (const id of used.keys()) {
      const i = this.holeIndex.get(id);
      const h = i === undefined ? undefined : this.holes[i];
      if (i === undefined || !h) continue;
      for (const j of this.stripHoles[h.strip] ?? []) this.holeNodes[j]?.classList.add("strip-used");
      this.holeNodes[i]?.classList.add("used");
    }
  }

  /** The circuit as a stand-alone SVG picture for File > Export. The green
   *  marks on the holes are an aid on the screen only, so they are left out. */
  exportSvg(caption: string): { svg: string; width: number; height: number } | null {
    this.hover(null, null);
    const green = this.holeNodes.filter((n) => n.classList.contains("strip-used"));
    const used = green.filter((n) => n.classList.contains("used"));
    for (const n of green) n.classList.remove("used", "strip-used");
    const picture = pictureOf([this.bbLayer, this.partsLayer, this.wiresLayer, this.tagsLayer], caption);
    for (const n of green) n.classList.add("strip-used");
    for (const n of used) n.classList.add("used");
    return picture;
  }

  // ---------- View ----------

  zoomBy(factor: number): void {
    const r = this.svg.getBoundingClientRect();
    this.zoomAround(r.width / 2, r.height / 2, factor);
  }

  /** Real size on screen: 0.1 inch of circuit is 0.1 inch on the monitor (96 px per inch). */
  actualSize(): void {
    this.zoomBy(0.96 / this.zoom);
  }

  panBy(dx: number, dy: number): void {
    this.autoFit = false;
    this.panX += dx;
    this.panY += dy;
    this.apply();
  }

  /** Everything on the workspace, as one box. */
  private contents(): Box | null {
    const boxes = this.boards.map((b) => this.boardBox(b));
    for (const p of this.editor.project.parts) {
      const def = this.editor.defs.get(p.kind);
      if (def) boxes.push(this.partBox(p, def));
    }
    // The bends of the wires that go around everything.
    for (const w of this.editor.project.wires) {
      for (const q of w.points) boxes.push({ minX: q.x, minY: q.y, maxX: q.x, maxY: q.y });
    }
    return joinBoxes([...boxes, ...this.tagBoxes()]);
  }

  /** A part's box on the workspace with its stretched legs. */
  private partBox(p: PlacedPart, def: PartDef): Box {
    const b = partBounds(p, def);
    for (const pin of Object.keys(p.legs ?? {})) {
      const w = pinWorld(p, def, pin);
      if (!w) continue;
      b.minX = Math.min(b.minX, w.x);
      b.minY = Math.min(b.minY, w.y);
      b.maxX = Math.max(b.maxX, w.x);
      b.maxY = Math.max(b.maxY, w.y);
    }
    return b;
  }

  /** Shows the whole circuit. */
  fit(): void {
    this.autoFit = true;
    const r = this.svg.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) return;
    // An empty workspace still gets a sensible zoom.
    const b = this.contents() ?? { minX: 0, minY: 0, maxX: 300, maxY: 200 };
    if (!this.editor.project.parts.length) {
      // Room for an Arduino beside the breadboard, or above it in a narrow view.
      if (r.width > r.height * 1.2) b.minX -= ROOM.width;
      else b.minY -= ROOM.height;
    }
    const side = Math.min(40, r.width / 12);
    // More room above than below: the message of a running program stands there.
    const top = Math.min(50, r.height / 8);
    const bottom = Math.min(30, r.height / 12);
    const w = Math.max(b.maxX - b.minX, 300);
    const h = Math.max(b.maxY - b.minY, 200);
    this.zoom = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, (r.width - side * 2) / w, (r.height - top - bottom) / h));
    this.panX = r.width / 2 - ((b.minX + b.maxX) / 2) * this.zoom;
    this.panY = (r.height + top - bottom) / 2 - ((b.minY + b.maxY) / 2) * this.zoom;
    this.apply();
  }

  private apply(): void {
    this.writing?.done(true);
    const t = `translate(${this.panX} ${this.panY}) scale(${this.zoom})`;
    this.grid.setAttribute("patternTransform", t);
    this.world.setAttribute("transform", t);
    this.events.onZoom(Math.round(this.zoom * 100));
  }

  private zoomAround(cx: number, cy: number, factor: number): void {
    const next = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, this.zoom * factor));
    const k = next / this.zoom;
    this.autoFit = false;
    this.panX = cx - (cx - this.panX) * k;
    this.panY = cy - (cy - this.panY) * k;
    this.zoom = next;
    this.apply();
  }

  private toWorld(clientX: number, clientY: number): Point {
    const r = this.svg.getBoundingClientRect();
    return { x: (clientX - r.left - this.panX) / this.zoom, y: (clientY - r.top - this.panY) / this.zoom };
  }

  private inside(e: PointerEvent): boolean {
    const r = this.svg.getBoundingClientRect();
    return e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
  }

  /** The part of the workspace that is on the screen. */
  private view(): Box {
    const r = this.svg.getBoundingClientRect();
    const a = this.toWorld(r.left, r.top);
    const b = this.toWorld(r.right, r.bottom);
    return { minX: a.x, minY: a.y, maxX: b.x, maxY: b.y };
  }

  /** Brings something new into view if it is outside. */
  private reveal(b: Box): void {
    const v = this.view();
    if (b.minX >= v.minX && b.minY >= v.minY && b.maxX <= v.maxX && b.maxY <= v.maxY) return;
    this.fit();
  }

  // ---------- Finding a place ----------

  /** How a part stands when it is taken from the Parts bin. */
  private turnOf(kind: string): Turn {
    return { rotation: 0, flipH: PLACED_FLIPPED.has(kind), flipV: false };
  }

  private probe(def: PartDef, turn: Turn, x: number, y: number): PlacedPart {
    const p: PlacedPart = { id: "", kind: def.kind, x, y, rotation: turn.rotation, flipH: turn.flipH, flipV: turn.flipV, props: {} };
    if (turn.legs) p.legs = turn.legs;
    return p;
  }

  /** Where each pin is when the part's corner is at (0, 0). */
  private pinOffsets(def: PartDef, turn: Turn): Point[] {
    const p = this.probe(def, turn, 0, 0);
    return def.pins.map((pin) => pinWorld(p, def, pin.name) ?? { x: pin.x, y: pin.y });
  }

  /** Where a part should go if its corner is dropped at (x, y). Parts made for
   *  breadboards snap so every pin lands in a free hole; others snap to a grid. */
  snap(def: PartDef, turn: Turn, x: number, y: number, moving = NOTHING): Point {
    if (!this.alignToGrid) return { x, y };
    const pins = this.pinOffsets(def, turn);
    const o = pins[0];
    if (def.breadboardFriendly && o) {
      // Try the holes nearest the first pin; take the first where every pin fits
      // and no hole is in use.
      const fx = x + o.x;
      const fy = y + o.y;
      const near = this.holes
        .map((h) => ({ h, d: Math.hypot(h.x - fx, h.y - fy) }))
        .filter((c) => c.d < SNAP_REACH)
        .sort((a, b) => a.d - b.d);
      let inUse: Point | null = null;
      for (const { h } of near) {
        // The rails are not on the terminal rows' 0.1 inch grid, so a pin
        // counts as in a hole within HOLE_REACH, as in the Rust netlist.
        const at = { x: h.x - o.x, y: h.y - o.y };
        const holes = pins.map((q) => this.holeNear({ x: at.x + q.x, y: at.y + q.y }));
        if (!holes.every((q) => q !== null)) continue;
        if (holes.every((q) => this.takenBy(q.id, moving) === null)) return at;
        inUse ??= at;
      }
      if (inUse) return inUse;
      // Not over a breadboard: keep pins on the holes' 0.1 inch grid anyway,
      // so the part drops straight into holes when a breadboard comes under it.
      const on = (v: number): number => Math.round((v - HOLE_OFFSET) / PITCH) * PITCH + HOLE_OFFSET;
      return { x: on(fx) - o.x, y: on(fy) - o.y };
    }
    return { x: Math.round(x / PITCH) * PITCH, y: Math.round(y / PITCH) * PITCH };
  }

  /** Snaps a placed part where it is (after turning or flipping). */
  snapPart(p: PlacedPart): Point {
    const def = this.editor.defs.get(p.kind);
    return def ? this.snap(def, p, p.x, p.y, { parts: new Set([p.id]), wires: new Set() }) : { x: p.x, y: p.y };
  }

  /** What is in a hole besides the things in `moving`, in words; null if it is free. */
  private takenBy(hole: string, moving = NOTHING): string | null {
    for (const u of this.used.get(hole) ?? []) {
      if ("wire" in u) {
        if (moving.wires.has(u.wire)) continue;
        return "a wire";
      }
      if (moving.parts.has(u.part)) continue;
      const p = this.editor.part(u.part);
      return p ? this.editor.label(p) : "a part";
    }
    return null;
  }

  /** The free hole nearest to `at` in the strip of `hole`. Holes that a part
   *  lies on come last: the student could not see the wire go in. */
  private freeInStrip(hole: Hole, at: Point, not: Set<string>): Hole | null {
    const free = (this.stripHoles[hole.strip] ?? [])
      .flatMap((i) => this.holes[i] ?? [])
      .filter((h) => !not.has(h.id) && this.takenBy(h.id) === null)
      .sort((a, b) => Math.hypot(a.x - at.x, a.y - at.y) - Math.hypot(b.x - at.x, b.y - at.y));
    return free.find((h) => !this.covered(h)) ?? free[0] ?? null;
  }

  /** True if a part lies on a hole. */
  private covered(h: Hole): boolean {
    const r = this.svg.getBoundingClientRect();
    const list = document.elementsFromPoint(r.left + this.panX + h.x * this.zoom, r.top + this.panY + h.y * this.zoom);
    return list.some((n) => n.closest(".part-body") !== null);
  }

  /** Holes joined to something, by strip. */
  private busyStrips(): Set<number> {
    const out = new Set<number>();
    for (const id of this.used.keys()) {
      const h = this.hole(id);
      if (h) out.add(h.strip);
    }
    return out;
  }

  private partBoxes(): Box[] {
    return this.editor.project.parts.flatMap((p) => {
      const def = this.editor.defs.get(p.kind);
      return def ? [this.partBox(p, def)] : [];
    });
  }

  /** The nearest free place to `c` (or the middle of the view) for a new part:
   *  legs in unused holes of unused strips, and not on top of another part. */
  private freePlace(def: PartDef, turn: Turn, to?: Point): Point {
    const v = this.view();
    const c = to ?? { x: (v.minX + v.maxX) / 2, y: (v.minY + v.maxY) / 2 };
    const taken = this.partBoxes();
    const own = partBounds(this.probe(def, turn, 0, 0), def);
    const boxAt = (at: Point): Box => ({ minX: at.x + own.minX, minY: at.y + own.minY, maxX: at.x + own.maxX, maxY: at.y + own.maxY });
    const near = <T extends Point>(list: T[]): T[] => {
      const mx = c.x - def.width / 2;
      const my = c.y - def.height / 2;
      return list
        .map((q) => ({ q, d: Math.hypot(q.x - mx, q.y - my) }))
        .sort((a, b) => a.d - b.d)
        .map(({ q }) => q);
    };
    const pins = this.pinOffsets(def, turn);
    const o = pins[0];
    if (def.breadboardFriendly && o) {
      const busy = this.busyStrips();
      const spots = near(this.holes.map((h) => ({ x: h.x - o.x, y: h.y - o.y })));
      for (const at of spots) {
        const box = boxAt(at);
        if (taken.some((b) => overlap(b, box, 1))) continue;
        const strips = pins.map((q) => this.holeNear({ x: at.x + q.x, y: at.y + q.y })?.strip);
        // A two-leg part never gets both legs in one strip.
        if (strips.some((s) => s === undefined || busy.has(s)) || (pins.length === 2 && strips[0] === strips[1])) continue;
        return at;
      }
    }
    // Beside the breadboards and parts.
    const solid = [...taken, ...this.boards.map((b) => this.boardBox(b))];
    const grid: Point[] = [];
    const all = joinBoxes([...solid, v]) ?? v;
    const step = 20;
    for (let x = Math.floor((all.minX - def.width) / step) * step; x <= all.maxX + step; x += step) {
      for (let y = Math.floor((all.minY - def.height) / step) * step; y <= all.maxY + step; y += step) grid.push({ x, y });
    }
    const free = near(grid).find((at) => !solid.some((b) => overlap(b, boxAt(at), PITCH)));
    const at = free ?? { x: c.x - def.width / 2, y: c.y - def.height / 2 };
    return this.snap(def, turn, at.x, at.y);
  }

  /** Lights up the holes the pins of moving parts will go into: green rings, or
   *  red where a hole is already used. Returns what it means, in words, and
   *  which used hole is in the way. */
  private showLanding(list: Array<{ p: PlacedPart; def: PartDef; label: string }>, moving: Moving): { text: string; warn: boolean; taken: string } {
    this.clearLanding();
    const pins = new Set<string>();
    const rings: SVGElement[] = [];
    const text: string[] = [];
    let warning = "";
    let taken = "";
    for (const { p, def, label } of list) {
      const spots = def.pins.map((pin) => {
        const at = pinWorld(p, def, pin.name);
        return { pin: pin.name, hole: at ? this.holeNear(at) : null };
      });
      const inHoles = spots.filter((s) => s.hole);
      for (const { pin, hole } of spots) {
        if (!hole) continue;
        pins.add(`${p.id}:${pin}`);
        const by = this.takenBy(hole.id, moving);
        rings.push(el("circle", { cx: hole.x, cy: hole.y, r: 4, class: `landing ${by ? "taken" : "ok"}` }));
        this.stripNodes[hole.strip]?.classList.add("landing");
        if (by && !taken) taken = `Hole ${this.holeText(hole.id)} is already used by ${by}.`;
      }
      const [a, b] = spots;
      if (spots.length === 2 && a?.hole && b?.hole && a.hole.strip === b.hole.strip && !warning) {
        warning = `Both legs of ${label} are in the same strip (${this.stripText(a.hole)}): the breadboard joins them together.`;
      }
      if (list.length > 1) continue;
      if (!inHoles.length) text.push(def.breadboardFriendly && this.boards.length ? `${label}: not on the breadboard yet.` : `${label}.`);
      else if (spots.length <= 4) text.push(`${label}: ${spots.map((s) => `${shortPin(s.pin)} ${s.hole ? `in ${this.holeText(s.hole.id)}` : "not in a hole"}`).join(", ")}.`);
      else text.push(`${label}: ${inHoles.length === spots.length ? `all ${spots.length} pins in holes` : `${inHoles.length} of ${spots.length} pins in holes`}.`);
    }
    this.overlay.append(...rings);
    this.landing = { parts: moving.parts, pins };
    return { text: taken || warning || text.join(" "), warn: taken !== "" || warning !== "", taken };
  }

  private clearLanding(): void {
    this.landing = null;
    for (const n of this.overlay.querySelectorAll(".landing")) n.remove();
    for (const n of this.bbLayer.querySelectorAll(".bb-strip.landing")) n.classList.remove("landing");
  }

  /** A strip in words: "column 12, rows a to e" or "the + rail". */
  private stripText(h: Hole): string {
    const name = splitHole(h.id).hole;
    if (/^[tb]p\d/.test(name)) return "the + rail";
    if (/^[tb]n\d/.test(name)) return "the − rail";
    const ids = (this.stripHoles[h.strip] ?? []).map((i) => splitHole(this.holes[i]?.id ?? "").hole);
    const first = ids[0] ?? name;
    const last = ids[ids.length - 1] ?? name;
    return `column ${first.slice(1)}, rows ${first[0]} to ${last[0]}`;
  }

  // ---------- Adding from the Parts bin ----------

  /** Puts a part in a free place near the middle of the view. */
  addPart(kind: string, props: Record<string, string> = {}): void {
    const def = this.editor.defs.get(kind);
    if (!def) return;
    const turn = this.turnOf(kind);
    const at = this.freePlace(def, turn);
    const p = this.editor.addPart(kind, at.x, at.y, props);
    if (!p) return;
    this.reveal(this.partBox(p, def));
    this.events.onStatus(`${this.editor.label(p)} added. Drag it where you want it.`);
  }

  /** Puts a breadboard beside what is on the workspace. */
  addBreadboard(kind: BreadboardKind, layout: BreadboardLayout): void {
    const box = this.contents();
    const x = box ? (box.minX + box.maxX - layout.width) / 2 : 0;
    const b = this.editor.addBreadboard(kind, x, box ? Math.ceil((box.maxY + 3 * PITCH) / PITCH) * PITCH : 0);
    if (!b) return;
    this.reveal({ minX: b.x, minY: b.y, maxX: b.x + layout.width, maxY: b.y + layout.height });
    this.events.onStatus(`${this.editor.breadboardLabel(b)} added. Drag it by its edge to move it.`);
  }

  /** Follows the pointer with something taken from the Parts bin until it is
   *  dropped. `show` moves the drawing, `drop` puts the thing on the workspace. */
  private place(e: PointerEvent, make: () => SVGGElement, show: (node: SVGGElement, at: Point) => void, drop: (at: Point) => void): void {
    const start = { x: e.clientX, y: e.clientY };
    let node: SVGGElement | null = null;
    const move = (ev: PointerEvent): void => {
      if (!node) {
        if (Math.hypot(ev.clientX - start.x, ev.clientY - start.y) <= 4) return;
        node = make();
        node.classList.add("placed");
        this.overlay.appendChild(node);
        document.body.classList.add("placing");
      }
      const inside = this.inside(ev);
      node.style.display = inside ? "" : "none";
      if (inside) show(node, this.toWorld(ev.clientX, ev.clientY));
      else this.clearLanding();
    };
    const end = (): void => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", end);
      document.body.classList.remove("placing");
      this.stopPlacing = null;
      node?.remove();
      this.clearLanding();
    };
    const up = (ev: PointerEvent): void => {
      const dropped = node !== null && this.inside(ev);
      end();
      if (dropped) drop(this.toWorld(ev.clientX, ev.clientY));
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", end);
    this.stopPlacing = end;
  }

  /** Starts dragging a part from the Parts bin. */
  beginPlace(kind: string, e: PointerEvent, props: Record<string, string> = {}): void {
    const def = this.editor.defs.get(kind);
    if (!def) return;
    const turn = this.turnOf(kind);
    const corner = (at: Point): Point => this.snap(def, turn, at.x - def.width / 2, at.y - def.height / 2);
    this.place(
      e,
      () => {
        const g = el("g");
        const body = el("g", { class: "part-body" });
        body.innerHTML = drawPart(def, props);
        if (turn.flipH) {
          body.setAttribute("transform", `translate(${def.width} 0) scale(-1 1)`);
          unmirrorText(body, true, false);
        }
        g.appendChild(body);
        return g;
      },
      (node, at) => {
        const s = corner(at);
        node.setAttribute("transform", `translate(${s.x} ${s.y})`);
        const l = this.showLanding([{ p: this.probe(def, turn, s.x, s.y), def, label: def.name }], NOTHING);
        this.events.onStatus(l.text, l.warn);
      },
      (at) => {
        let s = corner(at);
        const l = this.showLanding([{ p: this.probe(def, turn, s.x, s.y), def, label: def.name }], NOTHING);
        this.clearLanding();
        if (l.taken) s = this.freePlace(def, turn, at);
        const p = this.editor.addPart(kind, s.x, s.y, props);
        if (!p) return;
        const label = this.editor.label(p);
        if (l.taken) this.events.onStatus(`${l.taken} ${label} went to the nearest free place.`, true);
        else this.events.onStatus(l.warn ? l.text : `${label} added. ${this.hint({ type: "part", id: p.id })}`, l.warn);
      },
    );
  }

  /** Starts dragging a breadboard from the Parts bin. */
  beginPlaceBreadboard(kind: BreadboardKind, layout: BreadboardLayout, e: PointerEvent): void {
    // The corner for the pointer at (x, y): centred, on the 0.1 inch grid.
    const corner = (w: Point): Point => ({ x: Math.round((w.x - layout.width / 2) / PITCH) * PITCH, y: Math.round((w.y - layout.height / 2) / PITCH) * PITCH });
    this.place(
      e,
      () => drawBreadboard(layout, null).node,
      (node, at) => {
        const c = corner(at);
        node.setAttribute("transform", `translate(${c.x} ${c.y})`);
        this.events.onStatus(kind === "none" ? "" : `${BREADBOARD_NAMES[kind]}: release the button to put it here.`);
      },
      (at) => {
        const c = corner(at);
        const b = this.editor.addBreadboard(kind, c.x, c.y);
        if (b) this.events.onStatus(`${this.editor.breadboardLabel(b)} added. Drag it by its edge to move it.`);
      },
    );
  }

  // ---------- What is under the pointer ----------

  /** The part, wire or breadboard a shape belongs to. */
  private itemOf(target: Element): Item | null {
    const wire = target.closest<SVGGElement>("g.wire")?.dataset.wire;
    if (wire) return { type: "wire", id: wire };
    const part = target.closest<SVGGElement>("g.part")?.dataset.part ?? target.closest<SVGGElement>("g.tag")?.dataset.tag;
    if (part) return { type: "part", id: part };
    const board = target.closest<SVGGElement>("g.breadboard")?.dataset.bb;
    return board ? { type: "breadboard", id: board } : null;
  }

  /** The hole or pin at a place on the screen, looking through wires. A leg
   *  stands for its pin, except where a free hole of the same strip shows
   *  behind it. With `near` a pin close by counts as well (used when something
   *  is dropped). */
  private endpointAt(x: number, y: number, near = false, own = this.drag?.mode === "end" ? this.drag.id : undefined): Endpoint | null {
    const at = this.toWorld(x, y);
    let first: Endpoint | null = null;
    for (const node of document.elementsFromPoint(x, y)) {
      if (!(node instanceof SVGElement)) return first;
      const { end, pin } = node.dataset;
      if (node.closest("g.tag")) continue;
      const item = this.itemOf(node);
      if (item?.type === "wire") {
        // A wire's end stands for the hole or pin it is plugged into.
        const w = this.editor.wire(item.id);
        if (w && w.id !== own && (end === "from" || end === "to")) first ??= w[end];
        continue;
      }
      if (item?.type === "part") {
        if (pin && node.matches(".pin-hit, .leg-hit, .leg-bend")) {
          const e: Endpoint = { type: "pin", part: item.id, pin };
          if (!this.isTaken(e, own)) return e;
          first ??= e;
          continue;
        }
        // The body of a part covers the holes that lie under it.
        return first ?? (near ? this.pinNear(at, item.id) : null);
      }
      if (item?.type === "breadboard") {
        const h = this.holeNear(at, 7);
        const e: Endpoint | null = h && Math.abs(h.x - at.x) <= PITCH / 2 && Math.abs(h.y - at.y) <= PITCH / 2 ? { type: "hole", hole: h.id } : null;
        return e && (!first || (this.stripOf(first) === h?.strip && this.takenBy(e.hole) === null)) ? e : first;
      }
      if (node === this.svg) break;
    }
    return first ?? (near ? this.pinNear(at) : null);
  }

  private pinNear(at: Point, part?: string): Endpoint | null {
    let best: Endpoint | null = null;
    let bestD = 6;
    for (const p of this.editor.project.parts) {
      if (part && p.id !== part) continue;
      const def = this.editor.defs.get(p.kind);
      for (const pin of def?.pins ?? []) {
        const w = def ? pinWorld(p, def, pin.name) : null;
        const d = w ? Math.hypot(w.x - at.x, w.y - at.y) : Infinity;
        if (d < bestD) {
          bestD = d;
          best = { type: "pin", part: p.id, pin: pin.name };
        }
      }
    }
    return best;
  }

  /** A hole or pin in words, for messages: "hole a12", "LED 1 pin +". */
  private endpointText(e: Endpoint): string {
    if (e.type === "hole") return `hole ${this.holeText(e.hole)}`;
    const p = this.editor.part(e.part);
    return `${p ? this.editor.label(p) : e.part} pin ${shortPin(e.pin)}`;
  }

  // ---------- One wire in a hole ----------

  /** The hole or socket that the end of a wire uses up. Null for a leg that is
   *  not in a hole and for terminals: several wires can meet there. */
  private spotOf(e: Endpoint): string | null {
    if (e.type === "hole") return e.hole;
    const key = `${e.part}:${e.pin}`;
    const hole = this.editor.connections?.pinHoles[key];
    if (hole) return hole;
    return PROGRAM_BOARDS.has(this.editor.part(e.part)?.kind ?? "") ? key : null;
  }

  /** True if there is no room for a wire at `e`: another wire is there, or a
   *  part's leg fills the hole. `wire` is the one that is being moved. */
  private isTaken(e: Endpoint, wire?: string): boolean {
    const spot = this.spotOf(e);
    if (spot === null) return false;
    if ((this.wired.get(spot) ?? []).some((id) => id !== wire)) return true;
    return e.type === "hole" && this.takenBy(e.hole, wire ? { parts: NOTHING.parts, wires: new Set([wire]) } : NOTHING) !== null;
  }

  private stripOf(e: Endpoint): number | undefined {
    const hole = e.type === "hole" ? e.hole : this.editor.connections?.pinHoles[`${e.part}:${e.pin}`];
    return hole === undefined ? undefined : this.hole(hole)?.strip;
  }

  /** Finds room for the end of a wire at `e`: there, or in the nearest free
   *  hole of the same strip. `not` is where the other end is. */
  private fitWire(e: Endpoint, at: Point, wire?: string, not?: Endpoint): Fit {
    if (!this.isTaken(e, wire)) return { to: e, note: "" };
    const spot = this.spotOf(e) ?? "";
    const hole = this.hole(spot);
    if (hole) {
      const free = this.freeInStrip(hole, at, new Set(not?.type === "hole" ? [not.hole] : []));
      const why = `Hole ${this.holeText(spot)} is in use, and each hole takes one wire.`;
      if (free) return { to: { type: "hole", hole: free.id }, note: `${why} Hole ${this.holeText(free.id)} is joined to it, so the wire goes there.` };
      return { to: null, note: `${why} No other hole is free in ${this.stripText(hole)}: join it to an empty column first.` };
    }
    const p = e.type === "pin" ? this.editor.part(e.part) : undefined;
    const def = p ? this.editor.defs.get(p.kind) : undefined;
    const name = e.type === "pin" ? shortPin(e.pin) : "";
    const twin = def?.pins.find((q) => p && shortPin(q.name) === name && !this.isTaken({ type: "pin", part: p.id, pin: q.name }, wire));
    const share = /^(gnd|5v|3v3|3\.3v|vcc|vin|vbus|vsys)$/i.test(name) ? `take ${name} to a rail of the breadboard and share it there` : "take it to a free column of the breadboard and share it there";
    return { to: null, note: `Pin ${name} of ${p ? this.editor.label(p) : "the board"} is in use, and each pin takes one wire. ${twin ? `Use the other ${name} pin, or ${share}.` : `To join more to it, ${share}.`}` };
  }

  // ---------- Wires ----------

  /** The colour of a new wire: red from +, black from −, else the chosen one. */
  private colorFor(...ends: Array<Endpoint | null>): string {
    if (!this.autoWireColors) return this.wireColor;
    for (const e of ends) {
      const side = e ? polarity(e) : null;
      if (side) return side === "+" ? RED_WIRE : BLACK_WIRE;
    }
    return this.wireColor;
  }

  private joinEnds(from: Endpoint, to: Endpoint, note = ""): void {
    const w = this.editor.addWire(from, to, this.colorFor(from, to), this.curvyWires);
    if (!w) return;
    this.editor.select({ type: "wire", id: w.id });
    const [a, b] = [polarity(from), polarity(to)];
    const strip = this.stripOf(from);
    if (a && b && a !== b) this.events.onStatus("This wire joins + and − directly: a short circuit. Press Delete to remove it.", true);
    else if (strip !== undefined && strip === this.stripOf(to)) this.events.onStatus("Both ends of this wire are in the same strip, which the breadboard joins already. Press Delete to remove it.", true);
    else this.events.onStatus(note || `${colorName(w.color).replace(/^./, (c) => c.toUpperCase())} wire from ${this.endpointText(from)} to ${this.endpointText(to)}.`);
  }

  /** The end of a wire is let go at `ep`: the wire is made if there is room. */
  private joinAt(from: Endpoint, ep: Endpoint, at: Point, note = ""): void {
    if (sameEndpoint(ep, from)) return;
    const fit = this.fitWire(ep, at, undefined, from);
    if (fit.to) this.joinEnds(from, fit.to, fit.note || note);
    else this.events.onStatus(`No wire drawn. ${fit.note}`, true);
  }

  /** Draws the wire that is being made or moved, and rings the place it would
   *  go to: blue, or red where there is no room. */
  private preview(pts: Point[], color: string, curved: boolean, target: Endpoint | null, room = true): void {
    this.clearPreview();
    const ring = target ? this.endpointPos(target) : null;
    this.overlay.append(el("path", { d: wirePath(pts, curved), class: "wire-preview", stroke: color }));
    if (ring) this.overlay.append(el("circle", { cx: ring.x, cy: ring.y, r: 4.4, class: `target-ring${room ? "" : " taken"}` }));
  }

  private clearPreview(): void {
    for (const n of this.overlay.querySelectorAll(".wire-preview, .target-ring")) n.remove();
  }

  /** Remembers a clicked hole or pin as the first end of a wire. */
  private arm(e: Endpoint, note = ""): void {
    this.disarm();
    const at = this.endpointPos(e);
    if (!at) return;
    this.armed = e;
    this.overlay.append(el("circle", { cx: at.x, cy: at.y, r: 4.6, class: "armed-ring" }));
    this.events.onStatus(note || `${this.endpointText(e).replace(/^./, (c) => c.toUpperCase())}: click another hole or pin to join them with a wire, or drag from here.`);
  }

  private disarm(): boolean {
    const had = this.armed !== null;
    this.armed = null;
    this.clearPreview();
    this.overlay.querySelector(".armed-ring")?.remove();
    return had;
  }

  /** Esc: stops what the mouse is doing and puts everything back. */
  cancel(): boolean {
    if (this.stopPlacing) {
      this.stopPlacing();
      return true;
    }
    const d = this.drag;
    if (d) {
      this.finish();
      if (d.mode === "press") this.events.onPress(d.id, false);
      else if (d.mode === "move" || d.mode === "bend" || d.mode === "leg" || d.mode === "knob" || d.mode === "tag") this.editor.cancelMove();
      else if (d.mode === "band") this.editor.select(d.base);
      else this.render();
      this.events.onStatus("Cancelled.");
      return true;
    }
    return this.disarm();
  }

  /** Ends a drag: takes away its marks. */
  private finish(): void {
    this.drag = null;
    this.last = null;
    cancelAnimationFrame(this.scroller);
    this.scroller = 0;
    this.svg.classList.remove("panning", "wiring");
    this.clearPreview();
    this.clearLanding();
    this.overlay.querySelector(".band")?.remove();
    for (const v of this.wires.values()) v.node.classList.remove("moving");
  }

  // ---------- Pointer: down ----------

  private begin(e: PointerEvent, d: Drag): void {
    this.drag = d;
    this.last = e;
    this.svg.setPointerCapture(e.pointerId);
    if (d.mode === "pan") this.svg.classList.add("panning");
    // Labels let the holes behind them show while a wire is drawn.
    if (d.mode === "wire" || d.mode === "end") this.svg.classList.add("wiring");
  }

  private onPointerDown(e: PointerEvent): void {
    if (this.drag) return;
    // What was being typed elsewhere counts, and the keys now act on the circuit.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    document.getSelection()?.removeAllRanges();
    const target = e.target as Element;
    const from = this.toWorld(e.clientX, e.clientY);
    const start: Start = { sx: e.clientX, sy: e.clientY, from, moved: false };
    const pan = (menu: "" | "item" | "tag"): void => this.begin(e, { mode: "pan", panX: this.panX, panY: this.panY, menu, ...start });
    this.hover(null, null);
    const item = this.itemOf(target);
    const tag = target.closest<SVGGElement>("g.tag")?.dataset.tag;
    if (e.button === 1 || (e.button === 0 && this.space)) {
      e.preventDefault();
      pan("");
      return;
    }
    if (e.button === 2) {
      // The menu opens when the button is released; dragging moves the view.
      this.disarm();
      if (!item) this.editor.select(null);
      else if (tag || !this.editor.isSelected(item.type, item.id)) this.editor.select(item);
      pan(tag ? "tag" : "item");
      return;
    }
    if (e.button !== 0) return;
    e.preventDefault();
    this.writing?.done(true);
    const part = item?.type === "part" ? this.editor.part(item.id) : undefined;
    const more = e.shiftKey || e.ctrlKey;

    if (this.armed) {
      const ep = this.endpointAt(e.clientX, e.clientY);
      const first = this.armed;
      this.disarm();
      if (ep) {
        this.joinAt(first, ep, from);
        return;
      }
    }
    if (part && !tag && !e.altKey && !more && this.usePart(e, part, target, start)) return;
    // Several things are selected: a drag from any of them moves them all, also
    // from a hole or a leg.
    const group = !more && item !== null && this.editor.selected.length > 1 && this.editor.isSelected(item.type, item.id);
    if (part && tag && !more && !group) {
      this.editor.select({ type: "part", id: part.id });
      this.editor.checkpoint();
      this.events.onStatus("Drag the label where you want it. Double-click it to write in it; right-click it for colours.");
      this.begin(e, { mode: "tag", id: part.id, at: tagOffset(part) ?? { x: 0, y: 0 }, ...start });
      return;
    }
    if (!more && !group && this.startLeg(e, start)) return;
    const w = item?.type === "wire" ? this.editor.wire(item.id) : undefined;
    if (w && !more && !group) {
      this.startWire(e, w.id, target, start);
      return;
    }
    if (!w && !more && !group && (target.closest(".part-hits") || item?.type === "breadboard")) {
      const ep = this.endpointAt(e.clientX, e.clientY);
      if (ep) {
        this.startNewWire(e, ep, start);
        return;
      }
    }
    if (item && (group || !(item.type === "breadboard" && this.editor.isLocked(item)))) {
      this.startMove(e, item, more, start);
      return;
    }
    // The empty area (or a locked breadboard): draw a box round things.
    if (e.pointerType === "touch") {
      pan("");
      return;
    }
    const base = more ? [...this.editor.selected] : [];
    if (!more && this.editor.selected.length) this.editor.select(null);
    this.begin(e, { mode: "band", base, ...start });
  }

  /** Works a part with the mouse: the knobs of the DC supply at any time, and
   *  buttons, switches and sensors while the simulation runs. */
  private usePart(e: PointerEvent, p: PlacedPart, target: Element, start: Start): boolean {
    const prop = target.closest<SVGGElement>(".supply-knob")?.dataset.knob;
    const k = prop ? KNOBS[prop] : undefined;
    if (prop && k) {
      this.editor.select({ type: "part", id: p.id });
      this.editor.checkpoint();
      this.begin(e, { mode: "knob", id: p.id, prop, start: Number(p.props[prop] ?? k.start), ...start });
      return true;
    }
    if (!this.sim || target.closest(".part-hits")) return false;
    if (BUTTONS.has(p.kind)) {
      this.begin(e, { mode: "press", id: p.id, ...start });
      this.events.onPress(p.id, true);
      return true;
    }
    if (CONTROLS[p.kind]) {
      this.editor.select({ type: "part", id: p.id });
      this.events.onControl(p.id, (target.closest(".part-body") ?? target).getBoundingClientRect());
      return true;
    }
    if (TOGGLES.has(p.kind)) {
      this.editor.setProp(p.id, "on", p.props.on === "1" ? "0" : "1");
      return true;
    }
    return false;
  }

  /** Selects what was pressed and gets ready to move it with the rest. */
  private startMove(e: PointerEvent, item: Item, more: boolean, start: Start): void {
    const ed = this.editor;
    let only: Item | null = null;
    if (more) {
      ed.toggleSelected(item);
      this.events.onStatus(ed.selected.length ? `${ed.describe()} selected.` : "Nothing selected.");
      if (!ed.isSelected(item.type, item.id)) return;
    } else if (!ed.isSelected(item.type, item.id)) ed.select(item);
    // A click on one of several selected things selects only that one.
    else if (ed.selected.length > 1) only = item;
    const what = ed.carry(ed.selected, (h) => this.hole(h));
    const p = ed.selection?.type === "part" ? ed.part(ed.selection.id) : undefined;
    if (!what.parts.size && !what.boards.size && !what.ends.length && !what.bends.size) {
      this.events.onStatus(`${ed.describe()} ${ed.selected.length === 1 ? "is" : "are"} locked. Right-click and choose Unlock to move ${ed.selected.length === 1 ? "it" : "them"}.`);
      return;
    }
    if (!more) this.events.onStatus(ed.selected.length > 1 ? `${ed.describe()} selected. Drag to move them together.` : `${ed.describe()} selected. ${this.hint(item)}`);
    ed.checkpoint();
    this.begin(e, { mode: "move", what, part: p?.id ?? null, only, at: p ? { x: p.x, y: p.y } : { x: 0, y: 0 }, good: { x: 0, y: 0 }, taken: "", ...start });
  }

  /** Begins a wire at a hole, a pin or a leg. Where a wire is already, the new
   *  one starts in the free hole beside it. */
  private startNewWire(e: PointerEvent, ep: Endpoint, start: Start): void {
    const fit = this.fitWire(ep, start.from);
    if (ep.type === "pin") this.editor.select({ type: "part", id: ep.part });
    if (fit.to) this.begin(e, { mode: "wire", start: fit.to, note: fit.note.replace("goes there", "starts there"), ...start });
    else this.events.onStatus(fit.note, true);
  }

  /** What can be done with something, for the status bar. */
  private hint(i: Item): string {
    if (i.type === "breadboard") return "Drag to move it with the parts on it; Delete removes it.";
    if (i.type === "wire") return "Drag to bend it, double-click to add a bend, drag an end to move it.";
    const p = this.editor.part(i.id);
    if (p && PROGRAM_BOARDS.has(p.kind)) return "Double-click opens its code.";
    if (p && LEGS[p.kind]) return "Drag its body to move it, drag from a leg to draw a wire. The blue handles make a leg longer or shorter.";
    return "Drag to move it, Ctrl+R turns it, right-click for more.";
  }

  /** Pointer down on a wire: drag its end, drag a bend, or pull out a new bend. */
  private startWire(e: PointerEvent, id: string, target: Element, start: Start): void {
    const w = this.editor.wire(id);
    if (!w) return;
    const { end, bend } = (target as SVGElement).dataset;
    const already = this.editor.isSelected("wire", id);
    if (!already) this.editor.select({ type: "wire", id });
    if (end === "from" || end === "to") {
      this.events.onStatus("Drag the end of the wire to another hole or pin.");
      this.begin(e, { mode: "end", id, end, ...start });
      return;
    }
    this.events.onStatus(`Wire selected. ${this.hint({ type: "wire", id })}`);
    const points = w.points.map((p) => ({ ...p }));
    let index = Number(bend);
    if (bend === undefined) {
      index = this.segmentOf(id, start.from);
      points.splice(index, 0, start.from);
    }
    this.editor.checkpoint();
    this.begin(e, { mode: "bend", id, index, points, ...start });
  }

  /** Which gap between bend points is nearest to `at` (0 = before the first bend). */
  private segmentOf(id: string, at: Point): number {
    const w = this.editor.wire(id);
    const a = w ? this.endpointPos(w.from) : null;
    const b = w ? this.endpointPos(w.to) : null;
    return w && a && b ? nearestSegment([a, ...w.points, b], at).index : 0;
  }

  /** Pointer down on the handle of a leg: drag its end. With Alt, any leg can be
   *  taken by its end, or pulled into a new bend. The dots of bends that are
   *  there already can be dragged without Alt. */
  private startLeg(e: PointerEvent, start: Start): boolean {
    const target = document.elementsFromPoint(e.clientX, e.clientY).find((n): n is SVGElement => n.matches(e.altKey ? ".leg-grip, .leg-bend, .leg-end, .leg-hit" : ".leg-grip, .leg-bend, .leg-end, .wire-grab"));
    if (!target || !(e.altKey || target.matches(".leg-bend, .leg-grip"))) return false;
    const { pin, index: bend } = target.dataset;
    const p = this.editor.part(this.itemOf(target)?.id ?? "");
    const def = p ? this.editor.defs.get(p.kind) : undefined;
    if (!p || !def || !pin || !LEGS[p.kind]?.[pin] || p.props.locked === "1") return false;
    const all = legPoints(p.kind, pin, p.legs);
    const points = all.slice(1).map((q) => ({ ...q }));
    const isEnd = target.matches(".leg-end, .leg-grip");
    const end = pinWorld(p, def, pin) ?? start.from;
    let index = isEnd ? points.length - 1 : Number(bend);
    if (!isEnd && bend === undefined) {
      const at = toLocalPoint(p, def, start.from.x, start.from.y);
      index = nearestSegment(all, at).index;
      points.splice(index, 0, at);
    }
    this.editor.select({ type: "part", id: p.id });
    this.editor.checkpoint();
    this.begin(e, { mode: "leg", id: p.id, pin, index, points, isEnd, off: isEnd ? { x: start.from.x - end.x, y: start.from.y - end.y } : { x: 0, y: 0 }, taken: "", ...start });
    return true;
  }

  // ---------- Pointer: move ----------

  private onPointerMove(e: PointerEvent): void {
    const at = this.toWorld(e.clientX, e.clientY);
    this.pointer = at;
    this.svg.classList.toggle("stretch", e.altKey);
    this.events.onPointer(at.x / 100, at.y / 100);
    const d = this.drag;
    // A part from the Parts bin is over the workspace: it lights up its own holes.
    if (this.stopPlacing) return;
    if (!d) {
      const ep = this.endpointAt(e.clientX, e.clientY);
      this.hover(ep, e.target as Element);
      if (this.armed) {
        const a = this.endpointPos(this.armed);
        if (ep && a && !sameEndpoint(ep, this.armed)) {
          const { to } = this.fitWire(ep, at, undefined, this.armed);
          this.preview([a, this.endpointPos(to ?? ep) ?? at], this.colorFor(this.armed, ep), this.curvyWires, to ?? ep, to !== null);
        } else this.clearPreview();
      }
      return;
    }
    this.last = e;
    if (!d.moved && Math.hypot(e.clientX - d.sx, e.clientY - d.sy) < (d.mode === "wire" || d.mode === "pan" ? 5 : 3)) return;
    d.moved = true;
    this.dragTo(d, e);
    if (d.mode !== "pan" && d.mode !== "press" && d.mode !== "knob") this.scrollAtEdge();
  }

  private dragTo(d: Drag, e: PointerEvent): void {
    const at = this.toWorld(e.clientX, e.clientY);
    switch (d.mode) {
      case "pan":
        this.autoFit = false;
        this.panX = d.panX + e.clientX - d.sx;
        this.panY = d.panY + e.clientY - d.sy;
        this.apply();
        return;
      case "band":
        this.dragBand(d, at);
        return;
      case "move":
        this.dragMove(d, at);
        return;
      case "wire": {
        const a = this.endpointPos(d.start);
        const ep = this.endpointAt(e.clientX, e.clientY, true);
        const over = ep && !sameEndpoint(ep, d.start) ? ep : null;
        const fit = over ? this.fitWire(over, at, undefined, d.start) : null;
        const to = fit?.to ?? null;
        if (a) this.preview([a, (to && this.endpointPos(to)) ?? at], this.colorFor(d.start, to), this.curvyWires, to ?? over, to !== null);
        this.lightUp(to);
        if (fit && !to) this.events.onStatus(fit.note, true);
        else if (to) this.events.onStatus(fit?.note || `Release the button to join ${this.endpointText(d.start)} to ${this.endpointText(to)}.`);
        else this.events.onStatus(d.note || `Wire from ${this.endpointText(d.start)}: take it to another hole or pin.`);
        return;
      }
      case "end": {
        const w = this.editor.wire(d.id);
        const fixed = w ? this.endpointPos(d.end === "from" ? w.to : w.from) : null;
        if (!w || !fixed) return;
        const over = this.endpointAt(e.clientX, e.clientY, true);
        const fit = over ? this.fitWire(over, at, d.id, d.end === "from" ? w.to : w.from) : null;
        const to = fit?.to ?? null;
        const tip = (to && this.endpointPos(to)) ?? at;
        this.wires.get(d.id)?.node.classList.add("moving");
        this.preview(d.end === "from" ? [tip, ...w.points, fixed] : [fixed, ...w.points, tip], w.color, w.curved, to ?? over, to !== null);
        this.lightUp(to);
        if (fit && !to) this.events.onStatus(fit.note, true);
        else this.events.onStatus(to ? fit?.note || `Release the button to plug the wire into ${this.endpointText(to)}.` : "Take the end of the wire to a hole or pin.");
        return;
      }
      case "bend":
        this.dragBend(d, at, e.shiftKey);
        return;
      case "leg":
        this.dragLeg(d, at);
        return;
      case "tag":
        this.editor.setProp(d.id, "tagAt", tagAt({ x: d.at.x + at.x - d.from.x, y: d.at.y + at.y - d.from.y }), false);
        return;
      case "knob": {
        const k = KNOBS[d.prop];
        if (!k) return;
        // Drag up or to the right to turn the knob up.
        const v = k.clamp(d.start + (e.clientX - d.sx - (e.clientY - d.sy)) * k.perPx);
        this.editor.setProp(d.id, d.prop, String(v), false);
        this.events.onStatus(`${k.title}: ${k.show(v)}`);
        return;
      }
      case "press":
        return;
    }
  }

  private dragMove(d: Extract<Drag, { mode: "move" }>, at: Point): void {
    const ed = this.editor;
    let dx = at.x - d.from.x;
    let dy = at.y - d.from.y;
    const p = d.part ? ed.part(d.part) : undefined;
    const def = p ? ed.defs.get(p.kind) : undefined;
    const moving = this.movingOf(d.what);
    if (p && def) {
      const s = this.snap(def, p, d.at.x + dx, d.at.y + dy, moving);
      dx = s.x - d.at.x;
      dy = s.y - d.at.y;
    } else {
      // Several things, or a breadboard: whole steps, so legs stay in line with the holes.
      const step = this.alignToGrid || d.what.boards.size ? PITCH : 0.5;
      dx = Math.round(dx / step) * step;
      dy = Math.round(dy / step) * step;
    }
    ed.moveCarried(d.what, dx, dy, this.freeHole(moving));
    if (d.what.boards.size) {
      const more = [...d.what.parts.keys()].filter((id) => !ed.isSelected("part", id)).length;
      this.events.onStatus(`Moving ${ed.describe()}${more ? ` with ${plural(more, "part")}` : ""}.`);
      return;
    }
    const list = [...moving.parts].flatMap((id) => {
      const q = ed.part(id);
      const qd = q ? ed.defs.get(q.kind) : undefined;
      return q && qd ? [{ p: q, def: qd, label: ed.label(q) }] : [];
    });
    const l = this.showLanding(list, moving);
    d.taken = l.taken;
    if (!l.taken) d.good = { x: dx, y: dy };
    this.render();
    this.events.onStatus(l.text || `Moving ${ed.describe()}.`, l.warn);
  }

  private movingOf(c: Carried): Moving {
    return { parts: new Set(c.parts.keys()), wires: new Set(c.ends.map((q) => q.wire)) };
  }

  /** Finds the free hole at a place, for the ends of moved or pasted wires. */
  private freeHole(moving = NOTHING): (at: Point) => string | null {
    return (at) => {
      const h = this.holeNear(at);
      return h && this.takenBy(h.id, moving) === null ? h.id : null;
    };
  }

  private dragBand(d: Extract<Drag, { mode: "band" }>, at: Point): void {
    const b: Box = { minX: Math.min(d.from.x, at.x), minY: Math.min(d.from.y, at.y), maxX: Math.max(d.from.x, at.x), maxY: Math.max(d.from.y, at.y) };
    let rect = this.overlay.querySelector<SVGRectElement>(".band");
    if (!rect) {
      rect = el("rect", { class: "band" });
      this.overlay.appendChild(rect);
    }
    for (const [k, v] of [["x", b.minX], ["y", b.minY], ["width", b.maxX - b.minX], ["height", b.maxY - b.minY]] as const) rect.setAttribute(k, String(v));
    const ed = this.editor;
    const found: Item[] = [];
    // A breadboard only when all of it is in the box, so parts on it can be chosen alone.
    for (const bb of this.boards) {
      const q = this.boardBox(bb);
      if (q.minX >= b.minX && q.minY >= b.minY && q.maxX <= b.maxX && q.maxY <= b.maxY) found.push({ type: "breadboard", id: bb.placement.id });
    }
    for (const p of ed.project.parts) {
      const def = ed.defs.get(p.kind);
      if (def && overlap(this.partBox(p, def), b)) found.push({ type: "part", id: p.id });
    }
    for (const w of ed.project.wires) {
      const a = this.endpointPos(w.from);
      const z = this.endpointPos(w.to);
      if (a && z && crossesBox([a, ...w.points, z], b)) found.push({ type: "wire", id: w.id });
    }
    const all = [...d.base, ...found.filter((i) => !d.base.some((j) => j.type === i.type && j.id === i.id))];
    if (JSON.stringify(all) !== JSON.stringify(ed.selected)) ed.select(all);
    this.events.onStatus(all.length ? `${ed.describe()} selected.` : "Draw a box round the things you want to select.");
  }

  private dragBend(d: Extract<Drag, { mode: "bend" }>, at: Point, square: boolean): void {
    const w = this.editor.wire(d.id);
    const a = w ? this.endpointPos(w.from) : null;
    const b = w ? this.endpointPos(w.to) : null;
    if (!w || !a || !b) return;
    let to = { x: Math.round(at.x * 2) / 2, y: Math.round(at.y * 2) / 2 };
    if (square) {
      // Right angle: line the bend up with its neighbours.
      const prev = d.points[d.index - 1] ?? a;
      const next = d.points[d.index + 1] ?? b;
      const c1 = { x: prev.x, y: next.y };
      const c2 = { x: next.x, y: prev.y };
      to = Math.hypot(c1.x - at.x, c1.y - at.y) <= Math.hypot(c2.x - at.x, c2.y - at.y) ? c1 : c2;
    }
    d.points[d.index] = to;
    this.editor.setWirePoints(d.id, d.points.map((p) => ({ ...p })), false);
    this.events.onStatus("Bending the wire. Hold Shift for a right angle.");
  }

  private dragLeg(d: Extract<Drag, { mode: "leg" }>, at: Point): void {
    const p = this.editor.part(d.id);
    const def = p ? this.editor.defs.get(p.kind) : undefined;
    if (!p || !def) return;
    // The end drops into the nearest hole when close enough.
    const to = { x: at.x - d.off.x, y: at.y - d.off.y };
    const h = d.isEnd ? this.holeNear(to, LEG_SNAP) : null;
    const local = toLocalPoint(p, def, h?.x ?? to.x, h?.y ?? to.y);
    if (!d.isEnd) d.points[d.index] = { x: Math.round(local.x * 2) / 2, y: Math.round(local.y * 2) / 2 };
    this.editor.setLegs(p.id, d.pin, d.isEnd ? legTo(p.kind, d.pin, d.points, local) : d.points.map((q) => ({ ...q })), false);
    if (d.isEnd) {
      const l = this.showLanding([{ p, def, label: this.editor.label(p) }], { parts: new Set([p.id]), wires: NOTHING.wires });
      d.taken = l.taken;
      this.render();
      this.events.onStatus(l.text, l.warn);
    } else this.events.onStatus("Bending the leg. Double-click a bend to remove it.");
  }

  /** Makes all legs of a part longer or shorter by one hole. */
  stretchLegs(id: string, longer: boolean): void {
    const p = this.editor.part(id);
    const def = p ? this.editor.defs.get(p.kind) : undefined;
    if (!p || !def) return;
    const label = this.editor.label(p);
    const next = withLegs(p, def, longer ? PITCH : -PITCH);
    if (!next) {
      this.events.onStatus(`The legs of ${label} cannot get ${longer ? "longer" : "shorter"}.`, true);
      return;
    }
    const there = { ...p, ...next };
    for (const pin of Object.keys(next.legs)) {
      const at = pinWorld(there, def, pin);
      const h = at ? this.holeNear(at, LEG_SNAP) : null;
      if (!h) continue;
      const by = this.takenBy(h.id, { parts: new Set([id]), wires: NOTHING.wires });
      if (by) {
        this.events.onStatus(`The legs stay as they are: hole ${this.holeText(h.id)} is already used by ${by}.`, true);
        return;
      }
      next.legs[pin] = legTo(p.kind, pin, next.legs[pin] ?? [], toLocalPoint(there, def, h.x, h.y));
    }
    this.editor.reshape(id, next, legsAreNormal(p.kind, next.legs) ? null : next.legs);
    this.events.onStatus(`The legs of ${label} are ${longer ? "longer" : "shorter"} now. A blue handle changes one leg alone.`);
  }

  /** Scrolls the view while something is dragged near its edge. */
  private scrollAtEdge(): void {
    if (this.scroller) return;
    const step = (): void => {
      this.scroller = 0;
      const e = this.last;
      const d = this.drag;
      if (!e || !d) return;
      const r = this.svg.getBoundingClientRect();
      const edge = 22;
      const push = (v: number, lo: number, hi: number): number => (v < lo + edge ? Math.min(1, (lo + edge - v) / edge) : v > hi - edge ? -Math.min(1, (v - hi + edge) / edge) : 0);
      const dx = push(e.clientX, r.left, r.right) * 9;
      const dy = push(e.clientY, r.top, r.bottom) * 9;
      if (!dx && !dy) return;
      this.panBy(dx, dy);
      this.dragTo(d, e);
      this.scroller = requestAnimationFrame(step);
    };
    this.scroller = requestAnimationFrame(step);
  }

  // ---------- Pointer: up ----------

  private onPointerUp(e: PointerEvent): void {
    const d = this.drag;
    if (!d) return;
    this.finish();
    if (this.svg.hasPointerCapture(e.pointerId)) this.svg.releasePointerCapture(e.pointerId);
    const ed = this.editor;
    switch (d.mode) {
      case "pan":
        if (d.menu && !d.moved && e.type === "pointerup") this.events.onContextMenu(e.clientX, e.clientY, d.menu === "tag");
        return;
      case "press":
        this.events.onPress(d.id, false);
        return;
      case "band":
        if (!d.moved) this.events.onStatus("");
        return;
      case "wire": {
        if (!d.moved) {
          this.arm(d.start, d.note);
          return;
        }
        const ep = this.endpointAt(e.clientX, e.clientY, true);
        this.lightUp(null);
        if (ep && !sameEndpoint(ep, d.start)) this.joinAt(d.start, ep, this.toWorld(e.clientX, e.clientY), d.note);
        else this.events.onStatus("No wire drawn: release the button on a hole or a pin.");
        return;
      }
      case "end": {
        this.lightUp(null);
        const w = ed.wire(d.id);
        // The wire is no longer being dragged, so its own end has to be named.
        const ep = d.moved && w ? this.endpointAt(e.clientX, e.clientY, true, d.id) : null;
        const fit = ep && w ? this.fitWire(ep, this.toWorld(e.clientX, e.clientY), d.id, d.end === "from" ? w.to : w.from) : null;
        if (fit?.to && ed.setWireEnd(d.id, d.end, fit.to)) this.events.onStatus(fit.note || `Wire moved to ${this.endpointText(fit.to)}.`);
        else {
          this.render();
          if (fit && !fit.to) this.events.onStatus(`The wire stays where it was. ${fit.note}`, true);
          else if (d.moved) this.events.onStatus("The wire stays where it was: release its end on a hole or a pin.");
        }
        return;
      }
      case "move":
        if (!d.moved) {
          ed.dropCheckpoint();
          if (d.only) {
            ed.select(d.only);
            this.events.onStatus(`${ed.describe()} selected. ${this.hint(d.only)}`);
          }
          return;
        }
        if (d.taken) {
          // No room for its legs there: back to the last place where they fitted.
          ed.moveCarried(d.what, d.good.x, d.good.y, this.freeHole(this.movingOf(d.what)));
          this.events.onStatus(`${d.taken} ${ed.describe()} went to the nearest free place.`, true);
        }
        ed.endMove();
        return;
      case "leg":
        if (!d.moved) ed.dropCheckpoint();
        else if (d.taken) {
          ed.cancelMove();
          this.events.onStatus(`${d.taken} The leg stays where it was.`, true);
        } else ed.endMove();
        return;
      case "bend":
      case "knob":
      case "tag":
        if (d.moved) ed.endMove();
        else ed.dropCheckpoint();
        return;
    }
  }

  /** Double-click: a bend in a wire or leg, a board's code, a part's settings. */
  private onDoubleClick(e: MouseEvent): void {
    this.disarm();
    // The drawing holds the pointer during a click, so the event itself does
    // not tell what was clicked.
    const target = document.elementFromPoint(e.clientX, e.clientY);
    const item = target ? this.itemOf(target) : null;
    if (!item || !(target instanceof SVGElement)) return;
    if (item.type === "wire") {
      const w = this.editor.wire(item.id);
      const { bend, end } = target.dataset;
      if (!w || end) return;
      if (bend !== undefined) {
        this.editor.setWirePoints(w.id, w.points.filter((_, i) => i !== Number(bend)));
        this.events.onStatus("Bend removed.");
      } else {
        const at = this.toWorld(e.clientX, e.clientY);
        const points = [...w.points];
        points.splice(this.segmentOf(w.id, at), 0, { x: Math.round(at.x * 2) / 2, y: Math.round(at.y * 2) / 2 });
        this.editor.setWirePoints(w.id, points);
        this.events.onStatus("Bend added. Drag it; double-click it to remove it.");
      }
      return;
    }
    const p = item.type === "part" ? this.editor.part(item.id) : undefined;
    if (!p) return;
    if (target.classList.contains("leg-bend") && target.dataset.pin) {
      const pts = legPoints(p.kind, target.dataset.pin, p.legs).slice(1);
      pts.splice(Number(target.dataset.index), 1);
      this.editor.setLegs(p.id, target.dataset.pin, pts);
      this.events.onStatus("Bend removed.");
      return;
    }
    if (target.closest("g.tag")) this.editTag(p.id);
    else if (target.closest(".part-hits, .supply-knob")) return;
    else if (DIALOGS.has(p.kind)) this.events.onPartDialog(p.id);
    else if (PROGRAM_BOARDS.has(p.kind)) this.events.onOpenCode(p.id);
    // While simulating, a double-click works a button or switch twice.
    else if (!this.sim) this.editTag(p.id);
  }

  // ---------- Labels ----------

  private drawTags(): void {
    const ed = this.editor;
    const shown = new Set<string>();
    for (const p of ed.project.parts) {
      const def = ed.defs.get(p.kind);
      const part = this.parts.get(p.id);
      if (!def || !part || !hasTag(p)) continue;
      shown.add(p.id);
      let v = this.tags.get(p.id);
      if (!v) {
        v = new TagView(p.id);
        this.tags.set(p.id, v);
        this.tagsLayer.appendChild(v.node);
      }
      v.update(p, ed.label(p), this.tagPlace(p, def), part.box(p));
    }
    for (const [id, v] of this.tags) {
      if (shown.has(id)) continue;
      v.node.remove();
      this.tags.delete(id);
    }
  }

  /** The middle of a part's label on the workspace. */
  private tagPlace(p: PlacedPart, def: PartDef): Point {
    const c = partCentre(p, def);
    const off = tagOffset(p) ?? { x: 0, y: -def.height / 2 - 12 };
    return { x: c.x + off.x, y: c.y + off.y };
  }

  private tagBoxes(): Box[] {
    return this.editor.project.parts.flatMap((p) => {
      const def = this.editor.defs.get(p.kind);
      return def && hasTag(p) ? [tagBox(this.tagPlace(p, def), this.editor.label(p), tagSize(p))] : [];
    });
  }

  /** A good place for a label: close to its part, and clear of other parts,
   *  labels and wires if possible. Returned from the middle of the part. */
  private freeTagPlace(p: PlacedPart, def: PartDef, text: string, tags: Box[]): Point {
    const own = this.parts.get(p.id)?.box(p) ?? partBounds(p, def);
    const { width, height } = tagExtent(text, tagSize(p));
    const mid = { x: (own.minX + own.maxX) / 2, y: (own.minY + own.maxY) / 2 };
    const others = this.editor.project.parts.flatMap((q) => (q.id === p.id ? [] : [this.parts.get(q.id)?.box(q) ?? []].flat()));
    const wires = this.editor.project.wires.flatMap((w) => {
      const a = this.endpointPos(w.from);
      const b = this.endpointPos(w.to);
      return a && b ? [[a, ...w.points, b]] : [];
    });
    let best = { x: mid.x, y: own.minY - 6 - height / 2 };
    let least = Infinity;
    [5, 14, 26].forEach((gap, far) => {
      const up = own.minY - gap - height / 2;
      const down = own.maxY + gap + height / 2;
      const right = own.maxX + gap + width / 2;
      const left = own.minX - gap - width / 2;
      const spots: Point[] = [
        { x: mid.x, y: up },
        { x: right, y: mid.y },
        { x: left, y: mid.y },
        { x: right, y: up },
        { x: left, y: up },
        { x: mid.x, y: down },
        { x: right, y: down },
        { x: left, y: down },
      ];
      spots.forEach((at, i) => {
        const box = { minX: at.x - width / 2, minY: at.y - height / 2, maxX: at.x + width / 2, maxY: at.y + height / 2 };
        const hits = others.filter((b) => overlap(b, box, 1)).length + tags.filter((b) => overlap(b, box, 1)).length;
        const crossed = wires.filter((pts) => crossesBox(pts, box)).length;
        const cost = hits * 6 + crossed * 2 + far * 1.5 + i * 0.1;
        if (cost < least) {
          least = cost;
          best = at;
        }
      });
    });
    const c = partCentre(p, def);
    return { x: best.x - c.x, y: best.y - c.y };
  }

  /** Puts labels beside parts that have none, in one undo step. */
  addTags(parts: PlacedPart[]): number {
    const taken = this.tagBoxes();
    const all = this.editor.project.parts.map((p) => ({ ...p, props: { ...p.props } }));
    const list: Array<[string, Record<string, string | null>]> = [];
    for (const p of parts) {
      const def = this.editor.defs.get(p.kind);
      const copy = all.find((q) => q.id === p.id);
      if (!def || !copy || hasTag(p)) continue;
      const text = this.editor.label(p);
      const off = this.freeTagPlace(p, def, text, taken);
      const c = partCentre(p, def);
      taken.push(tagBox({ x: c.x + off.x, y: c.y + off.y }, text, tagSize(p)));
      const values = { tag: "1", tagAt: tagAt(off), tagColor: p.props.tagColor ?? nextTagColor(all) };
      Object.assign(copy.props, values);
      list.push([p.id, values]);
    }
    this.editor.setPropsOf(list);
    return list.length;
  }

  /** Turns or mirrors parts. A label that stood beside its part and now covers
   *  it moves aside; it is one step with the turn. */
  turning(act: () => boolean): boolean {
    const covers = (p: PlacedPart): boolean => {
      const def = this.editor.defs.get(p.kind);
      const own = this.parts.get(p.id)?.box(p);
      return def !== undefined && own !== undefined && overlap(own, tagBox(this.tagPlace(p, def), this.editor.label(p), tagSize(p)), -2);
    };
    const beside = this.editor.project.parts.filter((p) => hasTag(p) && !covers(p)).map((p) => p.id);
    if (!act()) return false;
    for (const id of beside) {
      const p = this.editor.part(id);
      if (p && covers(p)) this.resetTag(id, false);
    }
    return true;
  }

  /** Puts a label back beside its part. */
  resetTag(id: string, record = true): void {
    const p = this.editor.part(id);
    const def = p ? this.editor.defs.get(p.kind) : undefined;
    if (!p || !def || !hasTag(p)) return;
    const own = tagBox(this.tagPlace(p, def), this.editor.label(p), tagSize(p));
    const others = this.tagBoxes().filter((b) => JSON.stringify(b) !== JSON.stringify(own));
    this.editor.setProp(id, "tagAt", tagAt(this.freeTagPlace(p, def, this.editor.label(p), others)), record);
  }

  /** Lets the student write the label of a part, in the label itself. Enter
   *  or a click elsewhere keeps the text, Esc does not. */
  editTag(id: string): void {
    this.writing?.done(true);
    const ed = this.editor;
    const p = ed.part(id);
    const def = p ? ed.defs.get(p.kind) : undefined;
    if (!p || !def) return;
    ed.select({ type: "part", id });
    const off = hasTag(p) ? (tagOffset(p) ?? { x: 0, y: 0 }) : this.freeTagPlace(p, def, ed.label(p), this.tagBoxes());
    const color = hasTag(p) || p.props.tagColor ? tagColor(p)[0] : nextTagColor(ed.project.parts);
    const [, , fill, ink] = tagColor({ ...p, props: { tagColor: color } });
    const c = partCentre(p, def);
    const r = this.svg.getBoundingClientRect();
    const host = this.host.getBoundingClientRect();
    const input = document.createElement("input");
    input.className = "tag-input";
    input.maxLength = 40;
    input.spellcheck = false;
    input.value = ed.label(p);
    input.setAttribute("aria-label", `Label of ${ed.label(p)}`);
    const size = Math.max(12, Math.min(40, tagSize(p) * this.zoom));
    Object.assign(input.style, {
      left: `${r.left - host.left + this.panX + (c.x + off.x) * this.zoom}px`,
      top: `${r.top - host.top + this.panY + (c.y + off.y) * this.zoom}px`,
      fontSize: `${size}px`,
      background: fill,
      color: ink,
    });
    const grow = (): void => {
      input.style.width = `${Math.max(size * 5, textWidth(input.value, size) + size * 2)}px`;
    };
    grow();
    this.tags.get(id)?.node.classList.add("writing");
    const done = (keep: boolean): void => {
      if (this.writing?.input !== input) return;
      this.writing = null;
      input.remove();
      this.tags.get(id)?.node.classList.remove("writing");
      if (keep) this.setTag(id, input.value, off, color);
      else this.events.onStatus("Nothing was changed.");
    };
    this.writing = { input, done };
    input.addEventListener("input", grow);
    input.addEventListener("blur", () => done(true));
    input.addEventListener("keydown", (e) => {
      if (e.key !== "Enter" && e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      done(e.key === "Enter");
    });
    this.host.appendChild(input);
    input.focus();
    input.select();
    this.events.onStatus("Write the label and press Enter. An empty label is removed; Esc leaves it as it was.");
  }

  /** Keeps what was written in a label. */
  private setTag(id: string, text: string, off: Point, color: string): void {
    const ed = this.editor;
    const p = ed.part(id);
    if (!p) return;
    if (!text.trim()) {
      if (hasTag(p)) ed.setProps(id, { tag: null, label: null });
      this.events.onStatus("Label removed.");
      return;
    }
    const label = ed.ownName(p, text);
    if (!hasTag(p) || label !== (p.props.label ?? null)) ed.setProps(id, { tag: "1", label, tagAt: tagAt(off), tagColor: color });
    this.events.onStatus("Label written. Drag it where you want it; right-click it for colours.");
  }

  // ---------- Wheel ----------

  /** The mouse wheel zooms at the pointer and a touchpad scrolls, as two
   *  fingers do everywhere; Ctrl+wheel (and a pinch) always zooms. */
  private onWheel(e: WheelEvent): void {
    e.preventDefault();
    const target = e.target as Element;
    const p = this.editor.part(target.closest<SVGGElement>("g.part")?.dataset.part ?? "");
    const prop = target.closest<SVGGElement>(".supply-knob")?.dataset.knob;
    const k = prop ? KNOBS[prop] : undefined;
    const up = e.deltaY < 0;
    if (p && prop && k) {
      const v = k.clamp(Number(p.props[prop] ?? k.start) + (up ? k.wheel : -k.wheel));
      this.editor.setProp(p.id, prop, String(v));
      this.events.onStatus(`${k.title}: ${k.show(v)}`);
      return;
    }
    const c = this.sim && p ? CONTROLS[p.kind] : undefined;
    if (p && c && !e.ctrlKey) {
      const step = Math.max(1, Math.round((c.max - c.min) / 20));
      const v = Math.max(c.min, Math.min(c.max, Number(p.props[c.prop] ?? String(c.start)) + (up ? step : -step)));
      this.editor.setProp(p.id, c.prop, String(v));
      this.events.onStatus(`${this.editor.label(p)}: ${c.value(v)}`);
      return;
    }
    const r = this.svg.getBoundingClientRect();
    const at = { x: e.clientX - r.left, y: e.clientY - r.top };
    // Lines or pages instead of pixels (some mice and settings).
    const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? r.height : 1;
    // A wheel turns in whole notches; a touchpad sends a stream of small steps.
    // What a gesture began as, it stays.
    const old = (e as WheelEvent & { wheelDeltaY?: number }).wheelDeltaY ?? 0;
    const now = performance.now();
    if (now - this.wheel.at > 150) this.wheel.mouse = e.deltaMode !== 0 || (e.deltaX === 0 && old !== 0 && (old % 120 === 0 || Math.abs(old + 3 * e.deltaY) > 1));
    this.wheel.at = now;
    if (e.ctrlKey && !this.wheel.mouse) {
      this.zoomAround(at.x, at.y, Math.exp(-e.deltaY * unit * 0.01));
      return;
    }
    if (this.wheel.mouse && !e.shiftKey && !e.altKey) {
      const notches = old ? old / 120 : -(e.deltaY * unit) / 100;
      this.zoomAround(at.x, at.y, 1.15 ** Math.max(-4, Math.min(4, notches)));
      return;
    }
    const sideways = e.shiftKey && !e.deltaX;
    this.panBy(-(sideways ? e.deltaY : e.deltaX) * unit, sideways ? 0 : -e.deltaY * unit);
  }

  // ---------- Keyboard ----------

  /** Space held down: the mouse moves the view. */
  setSpace(down: boolean): void {
    this.space = down;
    this.svg.classList.toggle("hand", down);
  }

  /** Moves the selection one step with the arrow keys. */
  nudge(dx: number, dy: number, far: boolean): boolean {
    const ed = this.editor;
    if (this.drag) return false;
    if (!ed.selected.length) {
      this.panBy(-dx * 60, -dy * 60);
      return true;
    }
    const what = ed.carry(ed.selected, (h) => this.hole(h));
    if (!what.parts.size && !what.boards.size && !what.ends.length) return false;
    const p = ed.selection?.type === "part" ? ed.part(ed.selection.id) : undefined;
    const def = p ? ed.defs.get(p.kind) : undefined;
    const moving = this.movingOf(what);
    if (p && def && this.alignToGrid && !far) {
      // To the next place in that direction where the pins fit: the rails and
      // the rows are not evenly spaced.
      for (let k = 1; k <= 8; k++) {
        const s = this.snap(def, p, p.x + dx * PITCH * k, p.y + dy * PITCH * k, moving);
        const along = (s.x - p.x) * dx + (s.y - p.y) * dy;
        const across = Math.abs((s.x - p.x) * dy) + Math.abs((s.y - p.y) * dx);
        if (along <= 0 || across > 3 || !this.fits(what, s.x - p.x, s.y - p.y, moving)) continue;
        ed.checkpoint();
        ed.moveCarried(what, s.x - p.x, s.y - p.y);
        ed.endMove();
        return true;
      }
    }
    // Over the holes that are in use, to the next place where every leg fits.
    let step = PITCH * (far ? 5 : 1);
    for (let k = 0; k < 80 && !this.fits(what, dx * step, dy * step, moving); k++) step += PITCH;
    ed.checkpoint();
    ed.moveCarried(what, dx * step, dy * step, this.freeHole(moving));
    ed.endMove();
    return true;
  }

  /** True if no leg would come into a used hole when `what` moves by (dx, dy). */
  private fits(what: Carried, dx: number, dy: number, moving: Moving): boolean {
    if (what.boards.size) return true;
    return [...what.parts].every(([id, at]) => {
      const p = this.editor.part(id);
      const def = p ? this.editor.defs.get(p.kind) : undefined;
      if (!p || !def) return true;
      const there = { ...p, x: at.x + dx, y: at.y + dy };
      return def.pins.every((pin) => {
        const q = pinWorld(there, def, pin.name);
        const h = q ? this.holeNear(q) : null;
        return !h || this.takenBy(h.id, moving) === null;
      });
    });
  }

  // ---------- Copy and paste ----------

  get canPaste(): boolean {
    return this.clip !== null;
  }

  copy(): void {
    const clip = this.editor.copySelection((h) => this.hole(h));
    if (!clip) return;
    this.clip = clip;
    this.events.onStatus(`${this.editor.describe()} copied. Ctrl+V puts ${this.editor.selected.length === 1 ? "a copy" : "copies"} on the workspace.`);
  }

  cut(): void {
    this.copy();
    const one = this.editor.selected.length === 1;
    const what = this.editor.deleteSelection();
    if (what) this.events.onStatus(`${what} cut. Ctrl+V puts ${one ? "it" : "them"} back on the workspace.`);
  }

  duplicate(): void {
    const clip = this.editor.copySelection((h) => this.hole(h));
    if (clip) this.putClip(clip, null);
  }

  /** Pastes in a free place, near the pointer when it is over the workspace,
   *  or exactly where the things were copied from. */
  paste(inPlace = false): void {
    if (!this.clip) this.events.onStatus("Nothing to paste yet: select something and press Ctrl+C first.");
    else this.putClip(this.clip, this.pointer, inPlace);
  }

  private putClip(clip: Clip, near: Point | null, inPlace = false): void {
    const at = inPlace ? { x: 0, y: 0 } : this.freeOffset(clip, near);
    // Each end of a pasted wire goes into its own free hole.
    const gone = new Set<string>();
    for (const p of clip.parts) {
      const def = this.editor.defs.get(p.kind);
      for (const pin of def?.pins ?? []) {
        const q = def ? pinWorld(p, def, pin.name) : null;
        const h = q ? this.holeNear({ x: q.x + at.x, y: q.y + at.y }) : null;
        if (h) gone.add(h.id);
      }
    }
    const items = this.editor.paste(clip, at.x, at.y, (q) => {
      const h = this.holeNear(q);
      const free = h && (gone.has(h.id) || this.takenBy(h.id) !== null) ? this.freeInStrip(h, q, gone) : h;
      if (free) gone.add(free.id);
      return free?.id ?? null;
    });
    if (!items.length) {
      this.editor.cancelMove();
      this.events.onStatus("There is no free place for a copy of this wire here.", true);
      return;
    }
    const boxes = this.editor.selectedParts().flatMap((p) => {
      const def = this.editor.defs.get(p.kind);
      return def ? [this.partBox(p, def)] : [];
    });
    const box = joinBoxes(boxes);
    if (box) this.reveal(box);
    this.events.onStatus(`${this.editor.describe()} pasted. Drag to move ${items.length === 1 ? "it" : "them"}.`);
  }

  /** How far from the originals a copy should go: the shortest way to a place
   *  where nothing lies on top of something else and every leg that was in a
   *  hole is in a free one. */
  private freeOffset(clip: Clip, near: Point | null): Point {
    const ed = this.editor;
    const parts = clip.parts.flatMap((p) => {
      const def = ed.defs.get(p.kind);
      if (!def) return [];
      const pins = def.pins.map((pin) => pinWorld(p, def, pin.name) ?? { x: 0, y: 0 });
      return [{ box: this.partBox(p, def), pins, plugged: def.breadboardFriendly && clip.breadboards.length === 0 }];
    });
    const boards = clip.breadboards.flatMap((b) => {
      const layout = this.boards.find((q) => q.placement.kind === b.kind)?.layout;
      return layout ? [{ minX: b.x, minY: b.y, maxX: b.x + layout.width, maxY: b.y + layout.height }] : [];
    });
    const own = joinBoxes([...parts.map((p) => p.box), ...boards]);
    const taken = this.partBoxes();
    const solid = this.boards.map((b) => this.boardBox(b));
    const shift = (b: Box, dx: number, dy: number): Box => ({ minX: b.minX + dx, minY: b.minY + dy, maxX: b.maxX + dx, maxY: b.maxY + dy });
    if (!own) {
      // Only wires: one hole further, where both ends are free.
      const holes = Object.values(clip.holes);
      for (const [dx, dy] of [[0, 10], [10, 0], [0, -10], [-10, 0], [10, 10], [-10, 10], [20, 0], [-20, 0], [0, 20], [0, -20]] as const) {
        const free = holes.every((q) => {
          const h = this.holeNear({ x: q.x + dx, y: q.y + dy });
          return h !== null && !this.used.has(h.id);
        });
        if (holes.length && free) return { x: dx, y: dy };
      }
      return { x: 10, y: 0 };
    }
    const mid = { x: (own.minX + own.maxX) / 2, y: (own.minY + own.maxY) / 2 };
    const want = near ? { x: near.x - mid.x, y: near.y - mid.y } : { x: 20, y: 0 };
    const tries: Array<{ x: number; y: number; d: number }> = [];
    const reach = 60;
    const cx = Math.round(want.x / PITCH);
    const cy = Math.round(want.y / PITCH);
    for (let i = -reach; i <= reach; i++) {
      for (let j = -reach; j <= reach; j++) tries.push({ x: (cx + i) * PITCH, y: (cy + j) * PITCH, d: Math.hypot(i, j) });
    }
    tries.sort((a, b) => a.d - b.d);
    const clear = (t: Point): boolean =>
      parts.every((p) => {
        const b = shift(p.box, t.x, t.y);
        return !taken.some((q) => overlap(q, b, -1)) && (p.plugged || !solid.some((q) => overlap(q, b)));
      }) && boards.every((b) => ![...solid, ...taken].some((q) => overlap(q, shift(b, t.x, t.y), PITCH)));
    const inHoles = (t: Point): boolean =>
      parts.every(
        (p) =>
          !p.plugged ||
          p.pins.every((q) => {
            const h = this.holeNear({ x: q.x + t.x, y: q.y + t.y });
            return h !== null && !this.used.has(h.id);
          }),
      );
    const best = tries.find((t) => clear(t) && inHoles(t)) ?? tries.find((t) => clear(t) && parts.every((p) => !solid.some((q) => overlap(q, shift(p.box, t.x, t.y)))));
    if (best) return { x: best.x, y: best.y };
    // No room near by: below everything.
    const all = this.contents();
    return { x: 0, y: all ? Math.ceil((all.maxY + 2 * PITCH - own.minY) / PITCH) * PITCH : PITCH };
  }

  // ---------- Pointing: what is connected ----------

  /** Voltage at a hole or pin while simulating. */
  private voltageAt(endpoint: Endpoint): number | null {
    const sim = this.sim;
    if (!sim) return null;
    if (endpoint.type === "pin") return sim.pins[`${endpoint.part}:${endpoint.pin}`] ?? null;
    const strip = this.hole(endpoint.hole)?.strip;
    const pin = this.editor.connections?.nets.find((n) => strip !== undefined && n.strips.includes(strip))?.pins[0];
    return pin ? (sim.pins[pin] ?? null) : null;
  }

  /** The pointer is over a hole or pin (or over nothing): light up what is
   *  connected to it and say what it is. */
  private hover(ep: Endpoint | null, target: Element | null): void {
    const part = !ep && this.sim && target ? target.closest<SVGGElement>("g.part")?.dataset.part : undefined;
    const key = ep ? JSON.stringify(ep) : part ? `part ${part}` : "";
    if (key === this.hovered && !this.sim) return;
    if (key !== this.hovered) this.lightUp(ep);
    this.hovered = key;
    const p = part ? this.editor.part(part) : undefined;
    const st = part ? this.sim?.parts[part] : undefined;
    if (p && st) {
      this.events.onHover(`${this.editor.label(p)}: ${fmtV(Math.abs(st.voltage))}, ${fmtA(Math.abs(st.current))}`);
      return;
    }
    this.events.onHover(ep ? this.describeEndpoint(ep) : "");
  }

  /** Lights up a pin that is pointed at in the Inspector, or nothing. */
  pointAt(ep: Endpoint | null): void {
    this.hovered = ep ? "inspector" : "";
    this.lightUp(ep);
    this.events.onHover(ep ? this.describeEndpoint(ep) : "");
  }

  private describeEndpoint(ep: Endpoint): string {
    const conn = this.editor.connections;
    const pinKey = ep.type === "pin" ? `${ep.part}:${ep.pin}` : null;
    let title: string;
    if (ep.type === "hole") {
      const h = this.hole(ep.hole);
      title = `Hole ${this.holeText(ep.hole)}${h ? ` (${this.stripText(h)})` : ""}`;
    } else {
      const p = this.editor.part(ep.part);
      const def = p ? this.editor.defs.get(p.kind) : undefined;
      const full = def ? pinTitle(def, ep.pin) : "";
      const short = shortPin(ep.pin);
      // "+ (VCC): connect to 5V" has the name of the pin in it already.
      title = `${p ? this.editor.label(p) : ep.part} pin ${full.includes(`(${short}`) || full.startsWith(short) ? full : `${short}${full ? `: ${full}` : ""}`}`;
      const hole = conn?.pinHoles[pinKey ?? ""];
      if (hole) title += ` (in hole ${this.holeText(hole)})`;
    }
    const others = (this.netAt(ep)?.pins ?? []).filter((k) => k !== pinKey).map((k) => {
      const i = k.lastIndexOf(":");
      const p = this.editor.part(k.slice(0, i));
      return `${p ? this.editor.label(p) : k.slice(0, i)} ${shortPin(k.slice(i + 1))}`;
    });
    const v = this.voltageAt(ep);
    if (v !== null) title += ` = ${fmtV(v)}`;
    return others.length ? `${title} · connected to ${others.join(", ")}` : title;
  }

  private netAt(ep: Endpoint): { pins: string[]; strips: number[] } | undefined {
    const strip = ep.type === "hole" ? this.hole(ep.hole)?.strip : undefined;
    return this.editor.connections?.nets.find((n) => (ep.type === "pin" ? n.pins.includes(`${ep.part}:${ep.pin}`) : strip !== undefined && n.strips.includes(strip)));
  }

  /** Lights up a hole or pin with everything connected to it: holes, pins and wires. */
  private lightUp(ep: Endpoint | null): void {
    for (const n of this.lit) n.classList.remove("lit", "hover");
    this.lit = [];
    if (!ep) return;
    const light = (n: Element | null | undefined, cls: string): void => {
      if (!n) return;
      n.classList.add(cls);
      this.lit.push(n);
    };
    const net = this.netAt(ep);
    const own = ep.type === "hole" ? this.hole(ep.hole)?.strip : undefined;
    const strips = new Set(net?.strips ?? (own === undefined ? [] : [own]));
    const pins = new Set(net?.pins ?? []);
    for (const s of strips) {
      light(this.stripNodes[s], "lit");
      for (const i of this.stripHoles[s] ?? []) light(this.holeNodes[i], "lit");
    }
    for (const k of pins) {
      const i = k.lastIndexOf(":");
      light(this.parts.get(k.slice(0, i))?.pinNode(k.slice(i + 1)), "lit");
    }
    const on = (e: Endpoint): boolean => (e.type === "pin" ? pins.has(`${e.part}:${e.pin}`) : strips.has(this.hole(e.hole)?.strip ?? -1));
    if (net) for (const w of this.editor.project.wires) if (on(w.from) || on(w.to)) light(this.wires.get(w.id)?.node, "lit");
    if (ep.type === "hole") light(this.holeNodes[this.holeIndex.get(ep.hole) ?? -1], "hover");
    else light(this.parts.get(ep.part)?.pinNode(ep.pin), "hover");
  }
}
