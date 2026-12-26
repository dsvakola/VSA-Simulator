// The open project and everything that changes it: adding, moving, rotating
// and deleting parts and wires, with undo and redo.
import {
  DEV_BOARDS,
  chipKind,
  errorText,
  getConnections,
  FIRST_BOARD,
  holeName,
  splitHole,
  type BreadboardKind,
  type BreadboardPlacement,
  type Connections,
  type Endpoint,
  type PartDef,
  type PlacedPart,
  type Project,
  type Wire,
} from "./api";
import { normaliseAngle, partCentre, type Point } from "./geometry";

export type ItemType = "part" | "wire" | "breadboard";
/** One thing that can be selected on the workspace. */
export interface Item {
  type: ItemType;
  id: string;
}
export type Selection = Item | null;

const HISTORY_LIMIT = 200;

/** Board settings that belong to the Code tab: the code, and the program built
 *  from it. They are not part of the circuit's undo history. */
const CODE_PROPS = new Set(["code", "codeLang", "program", "programOf", "programName", "programBytes", "programHz", "programFor"]);

/** The settings of a part that change its drawing or the circuit. */
export function circuitProps(p: PlacedPart): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(p.props)) if (!CODE_PROPS.has(k)) out[k] = v;
  return out;
}

function codeProps(p: PlacedPart): Record<string, string> | null {
  let out: Record<string, string> | null = null;
  for (const [k, v] of Object.entries(p.props)) if (CODE_PROPS.has(k)) (out ??= {})[k] = v;
  return out;
}

/** One undo step: the circuit as text, and the code of its boards. The code is
 *  only referred to, so long programs are not copied at every step. */
interface Snapshot {
  circuit: string;
  code: Map<string, Record<string, string>>;
}

export const newProject = (kind: BreadboardKind = "half"): Project => ({
  format: 3,
  breadboard: "none",
  breadboards: kind === "none" ? [] : [{ id: FIRST_BOARD, kind, x: 0, y: 0 }],
  parts: [],
  wires: [],
});

/** Names shown for each breadboard size. */
export const BREADBOARD_NAMES: Record<Exclude<BreadboardKind, "none">, string> = {
  full: "Full breadboard",
  half: "Half breadboard",
  mini: "Mini breadboard",
  double: "Double breadboard",
  doubleFull: "Double full breadboard",
};

const DEFAULT_PROPS: Record<string, Record<string, string>> = {
  led: { color: "red" },
  resistor: { ohms: "220" },
};

/** Two-leg LEDs are placed as they are usually drawn: the cathode (−) on the
 *  left and the longer, bent anode (+) leg on the right. */
export const PLACED_FLIPPED = new Set(["led", "rgb-led-2pin"]);

/** What moves together in a drag, and where each thing was when it began. */
export interface Carried {
  parts: Map<string, Point>;
  boards: Map<string, Point>;
  /** Bend points of wires that move as a whole. */
  bends: Map<string, Point[]>;
  /** Selected wires with an end in a hole that does not move along: the end
   *  goes to the hole the same distance away. */
  ends: Array<{ wire: string; end: "from" | "to"; at: Point; was: Endpoint }>;
}

/** Copied parts, wires and breadboards. */
export interface Clip {
  parts: PlacedPart[];
  wires: Wire[];
  breadboards: BreadboardPlacement[];
  /** Where the holes used by the copied wires are. */
  holes: Record<string, Point>;
}

const sameEnd = (a: Endpoint, b: Endpoint): boolean =>
  a.type === "hole" ? b.type === "hole" && a.hole === b.hole : b.type === "pin" && a.part === b.part && a.pin === b.pin;

/** Every pin that is plugged into a hole or has a wire on it. */
export function connectedPins(c: Connections | null, wires: Wire[]): Set<string> {
  const out = new Set<string>(Object.keys(c?.pinHoles ?? {}));
  for (const w of wires) for (const e of [w.from, w.to]) if (e.type === "pin") out.add(`${e.part}:${e.pin}`);
  return out;
}

/** How many times different parts are joined to each other. */
export const joints = (c: Connections | null): number =>
  (c?.nets ?? []).filter((n) => new Set(n.pins.map((k) => k.slice(0, k.lastIndexOf(":")))).size > 1).length;

export class Editor {
  project: Project = newProject();
  /** Everything that is selected, in the order it was chosen. */
  selected: Item[] = [];
  connections: Connections | null = null;
  path: string | null = null;
  name = "Untitled";
  dirty = false;
  private undoStack: Snapshot[] = [];
  private redoStack: Snapshot[] = [];
  /** What could be redone before the last checkpoint, in case it is dropped. */
  private redoBefore: Snapshot[] = [];
  private listeners: Array<() => void> = [];
  private connectionsTicket = 0;

  constructor(
    readonly defs: Map<string, PartDef>,
    private readonly onError: (msg: string) => void,
  ) {}

  subscribe(fn: () => void): void {
    this.listeners.push(fn);
  }

  /** Tells every view to redraw, and refreshes the connection list. */
  notify(refreshConnections = true): void {
    for (const fn of this.listeners) fn();
    if (refreshConnections) void this.refreshConnections();
  }

  private async refreshConnections(): Promise<void> {
    const ticket = ++this.connectionsTicket;
    try {
      const c = await getConnections(this.bare());
      if (ticket !== this.connectionsTicket) return;
      this.connections = c;
      for (const fn of this.listeners) fn();
    } catch (e) {
      this.onError(errorText(e));
    }
  }

  /** The project without its programs, for calls that only need the circuit. */
  private bare(): Project {
    return { ...this.project, parts: this.project.parts.map((p) => ({ ...p, props: circuitProps(p) })) };
  }

  // ---------- Undo and redo ----------

  private take(): Snapshot {
    const code = new Map<string, Record<string, string>>();
    for (const p of this.project.parts) {
      const c = codeProps(p);
      if (c) code.set(p.id, c);
    }
    return { circuit: JSON.stringify(this.bare()), code };
  }

  /** Saves the current state so the next change can be undone. */
  checkpoint(): void {
    this.undoStack.push(this.take());
    if (this.undoStack.length > HISTORY_LIMIT) this.undoStack.shift();
    this.redoBefore = this.redoStack;
    this.redoStack = [];
  }

  /** Throws away the last checkpoint (used when a drag did not move anything). */
  dropCheckpoint(): void {
    this.undoStack.pop();
    this.redoStack = this.redoBefore;
    this.redoBefore = [];
  }

  /** Puts everything back as it was at the last checkpoint (Esc in a drag). */
  cancelMove(): void {
    const prev = this.undoStack.pop();
    if (prev === undefined) return;
    this.redoStack = this.redoBefore;
    this.redoBefore = [];
    this.restore(prev, this.dirty);
  }

  private changed(dirty = true): void {
    this.dirty = dirty;
    this.notify();
  }

  get canUndo(): boolean {
    return this.undoStack.length > 0;
  }

  get canRedo(): boolean {
    return this.redoStack.length > 0;
  }

  undo(): boolean {
    const prev = this.undoStack.pop();
    if (prev === undefined) return false;
    this.redoStack.push(this.take());
    this.restore(prev);
    return true;
  }

  redo(): boolean {
    const next = this.redoStack.pop();
    if (next === undefined) return false;
    this.undoStack.push(this.take());
    this.restore(next);
    return true;
  }

  /** Goes back to a saved state. The code in the Code tab has its own undo, so
   *  undoing a change to the circuit keeps the code as it is now. */
  private restore(s: Snapshot, dirty = true): void {
    const state = JSON.parse(s.circuit) as Project;
    for (const p of state.parts) {
      const now = this.part(p.id);
      Object.assign(p.props, (now ? codeProps(now) : s.code.get(p.id)) ?? {});
    }
    this.project = state;
    this.selected = this.selected.filter((i) => this.exists(i));
    this.changed(dirty);
  }

  // ---------- Code ----------

  /** Called when the code of a board changes (typing in the Code tab). */
  onCodeChange: (() => void) | null = null;

  /** Changes a board's code settings. Not part of the circuit's undo history,
   *  and the views are not redrawn: the Code tab shows the change itself. */
  setCode(id: string, values: Record<string, string | null>): void {
    const p = this.part(id);
    if (!p) return;
    let changed = false;
    for (const [k, v] of Object.entries(values)) {
      if (v === null) {
        if (k in p.props) {
          delete p.props[k];
          changed = true;
        }
      } else if (p.props[k] !== v) {
        p.props[k] = v;
        changed = true;
      }
    }
    if (!changed) return;
    this.dirty = true;
    this.onCodeChange?.();
  }

  // ---------- Projects ----------

  /** Called when another project is opened, before the views are redrawn. */
  onLoad: (() => void) | null = null;

  load(project: Project, path: string | null, name: string): void {
    this.onLoad?.();
    // Rust lists the breadboards of every project it opens; this covers any other source.
    if (!Array.isArray(project.breadboards)) {
      project.breadboards = project.breadboard && project.breadboard !== "none" ? [{ id: FIRST_BOARD, kind: project.breadboard, x: 0, y: 0 }] : [];
      project.breadboard = "none";
    }
    // The chip a development board's program was built for: another chip needs a new build.
    for (const p of project.parts) if (p.props.program && DEV_BOARDS.has(p.kind)) p.props.programFor ??= chipKind(p);
    this.project = project;
    this.path = path;
    this.name = name;
    this.dirty = false;
    this.selected = [];
    this.undoStack = [];
    this.redoStack = [];
    this.redoBefore = [];
    this.connections = null;
    this.notify();
  }

  markSaved(path: string, name: string): void {
    this.path = path;
    this.name = name;
    this.dirty = false;
    this.notify(false);
  }

  // ---------- Finding things ----------

  part(id: string): PlacedPart | undefined {
    return this.project.parts.find((p) => p.id === id);
  }

  wire(id: string): Wire | undefined {
    return this.project.wires.find((w) => w.id === id);
  }

  breadboard(id: string): BreadboardPlacement | undefined {
    return this.project.breadboards.find((b) => b.id === id);
  }

  private exists(i: Item): boolean {
    return (i.type === "part" ? this.part(i.id) : i.type === "wire" ? this.wire(i.id) : this.breadboard(i.id)) !== undefined;
  }

  /** The name a part has if the student gives it none, for example "LED 2". Two
   *  boards of the same kind are numbered as well. The same rule as in vra-core. */
  defaultLabel(p: PlacedPart): string {
    const def = this.defs.get(p.kind);
    if (!def) return p.id;
    const n = p.id.match(/(\d+)$/)?.[1] ?? "";
    if (def.category === "boards" && this.project.parts.filter((q) => q.kind === p.kind).length < 2) return def.name;
    return `${def.name} ${n}`.trim();
  }

  /** Name shown to students: their own name for the part, or for example "LED 2". */
  label(p: PlacedPart): string {
    return p.props.label?.trim() || this.defaultLabel(p);
  }

  /** Name shown to students, for example "Half breadboard 2". */
  breadboardLabel(b: BreadboardPlacement): string {
    const name = b.kind === "none" ? "Breadboard" : BREADBOARD_NAMES[b.kind];
    const n = this.project.breadboards.length > 1 ? b.id.replace(/^bb/, "") : "";
    return `${name} ${n}`.trim();
  }

  isLocked(i: Item): boolean {
    if (i.type === "part") return this.part(i.id)?.props.locked === "1";
    if (i.type === "breadboard") return this.breadboard(i.id)?.locked === true;
    return false;
  }

  /** Locks parts and breadboards in place, or lets them move again. */
  setLocked(items: Item[], on: boolean): void {
    const list = items.filter((i) => i.type !== "wire" && this.isLocked(i) !== on);
    if (!list.length) return;
    this.checkpoint();
    for (const i of list) {
      const p = i.type === "part" ? this.part(i.id) : undefined;
      const b = i.type === "breadboard" ? this.breadboard(i.id) : undefined;
      if (p) {
        if (on) p.props.locked = "1";
        else delete p.props.locked;
      }
      if (b) {
        if (on) b.locked = true;
        else delete b.locked;
      }
    }
    this.changed();
  }

  // ---------- Selecting ----------

  /** The selected thing when exactly one is selected, else null. */
  get selection(): Selection {
    return this.selected.length === 1 ? (this.selected[0] ?? null) : null;
  }

  isSelected(type: ItemType, id: string): boolean {
    return this.selected.some((i) => i.type === type && i.id === id);
  }

  select(sel: Selection | Item[]): void {
    this.selected = Array.isArray(sel) ? sel.filter((i) => this.exists(i)) : sel ? [sel] : [];
    this.notify(false);
  }

  /** Adds one thing to the selection, or takes it out (Shift or Ctrl + click). */
  toggleSelected(i: Item): void {
    this.select(this.isSelected(i.type, i.id) ? this.selected.filter((s) => s.type !== i.type || s.id !== i.id) : [...this.selected, i]);
  }

  selectAll(): void {
    this.select([
      ...this.project.breadboards.map((b): Item => ({ type: "breadboard", id: b.id })),
      ...this.project.parts.map((p): Item => ({ type: "part", id: p.id })),
      ...this.project.wires.map((w): Item => ({ type: "wire", id: w.id })),
    ]);
  }

  selectedParts(): PlacedPart[] {
    return this.selected.flatMap((i) => (i.type === "part" ? (this.part(i.id) ?? []) : []));
  }

  selectedWires(): Wire[] {
    return this.selected.flatMap((i) => (i.type === "wire" ? (this.wire(i.id) ?? []) : []));
  }

  /** The selection in words: "LED 1", "2 parts and 3 wires". */
  describe(items: Item[] = this.selected): string {
    const one = items.length === 1 ? items[0] : undefined;
    if (one) {
      const p = one.type === "part" ? this.part(one.id) : undefined;
      const b = one.type === "breadboard" ? this.breadboard(one.id) : undefined;
      return p ? this.label(p) : b ? this.breadboardLabel(b) : "Wire";
    }
    const count = (t: ItemType, word: string): string[] => {
      const n = items.filter((i) => i.type === t).length;
      return n ? [`${n} ${word}${n === 1 ? "" : "s"}`] : [];
    };
    const words = [...count("breadboard", "breadboard"), ...count("part", "part"), ...count("wire", "wire")];
    const last = words.pop() ?? "Nothing";
    return words.length ? `${words.join(", ")} and ${last}` : last;
  }

  // ---------- Adding ----------

  private nextId(kind: string): string {
    let n = 1;
    const used = new Set(this.project.parts.map((p) => p.id));
    while (used.has(`${kind}${n}`)) n++;
    return `${kind}${n}`;
  }

  private nextWireId(): string {
    let n = this.project.wires.length + 1;
    const used = new Set(this.project.wires.map((w) => w.id));
    while (used.has(`w${n}`)) n++;
    return `w${n}`;
  }

  private nextBoardId(): string {
    let n = 1;
    const used = new Set(this.project.breadboards.map((b) => b.id));
    while (used.has(`bb${n}`)) n++;
    return `bb${n}`;
  }

  addPart(kind: string, x: number, y: number, props: Record<string, string> = {}): PlacedPart | null {
    if (!this.defs.has(kind)) return null;
    this.checkpoint();
    const p: PlacedPart = {
      id: this.nextId(kind),
      kind,
      x,
      y,
      rotation: 0,
      flipH: PLACED_FLIPPED.has(kind),
      flipV: false,
      props: { ...(DEFAULT_PROPS[kind] ?? {}), ...props },
    };
    this.project.parts.push(p);
    this.selected = [{ type: "part", id: p.id }];
    this.changed();
    return p;
  }

  addWire(from: Endpoint, to: Endpoint, color: string, curved = false): Wire | null {
    if (sameEnd(from, to)) return null;
    this.checkpoint();
    const w: Wire = { id: this.nextWireId(), from, to, color, points: [], curved };
    this.project.wires.push(w);
    this.changed();
    return w;
  }

  /** Puts a new breadboard on the workspace at (x, y), on the 0.1 inch grid. */
  addBreadboard(kind: BreadboardKind, x: number, y: number): BreadboardPlacement | null {
    if (kind === "none") return null;
    this.checkpoint();
    const b: BreadboardPlacement = { id: this.nextBoardId(), kind, x: Math.round(x / 10) * 10, y: Math.round(y / 10) * 10 };
    this.project.breadboards.push(b);
    this.selected = [{ type: "breadboard", id: b.id }];
    this.changed();
    return b;
  }

  // ---------- Moving ----------

  /** Works out what moves with these things: the parts plugged into a moving
   *  breadboard, and the bends of wires that move as a whole. */
  carry(items: Item[], holeAt: (hole: string) => Point | null): Carried {
    const free = items.filter((i) => !this.isLocked(i));
    const c: Carried = { parts: new Map(), boards: new Map(), bends: new Map(), ends: [] };
    for (const i of free) {
      const p = i.type === "part" ? this.part(i.id) : undefined;
      const b = i.type === "breadboard" ? this.breadboard(i.id) : undefined;
      if (p) c.parts.set(p.id, { x: p.x, y: p.y });
      if (b) c.boards.set(b.id, { x: b.x, y: b.y });
    }
    if (c.boards.size) {
      for (const [pin, hole] of Object.entries(this.connections?.pinHoles ?? {})) {
        if (!c.boards.has(splitHole(hole).board)) continue;
        const p = this.part(pin.slice(0, pin.lastIndexOf(":")));
        if (p) c.parts.set(p.id, { x: p.x, y: p.y });
      }
    }
    const moves = (e: Endpoint): boolean => (e.type === "hole" ? c.boards.has(splitHole(e.hole).board) : c.parts.has(e.part));
    for (const w of this.project.wires) {
      const chosen = free.some((i) => i.type === "wire" && i.id === w.id);
      const whole = moves(w.from) && moves(w.to);
      if (w.points.length && (whole || (chosen && items.length > 1))) c.bends.set(w.id, w.points.map((q) => ({ ...q })));
      if (!chosen || whole || items.length < 2) continue;
      for (const end of ["from", "to"] as const) {
        const e = w[end];
        const at = e.type === "hole" && !moves(e) ? holeAt(e.hole) : null;
        if (at) c.ends.push({ wire: w.id, end, at, was: e });
      }
    }
    return c;
  }

  /** Moves everything in `c` to (dx, dy) from where it was. Call checkpoint()
   *  first and endMove() at the end. `holeNear` finds the hole at a place. */
  moveCarried(c: Carried, dx: number, dy: number, holeNear: (at: Point) => string | null = () => null): void {
    for (const [id, at] of c.boards) {
      const b = this.breadboard(id);
      if (b) Object.assign(b, { x: at.x + dx, y: at.y + dy });
    }
    for (const [id, at] of c.parts) {
      const p = this.part(id);
      if (p) Object.assign(p, { x: at.x + dx, y: at.y + dy });
    }
    for (const [id, pts] of c.bends) {
      const w = this.wire(id);
      if (w) w.points = pts.map((q) => ({ x: q.x + dx, y: q.y + dy }));
    }
    for (const e of c.ends) {
      const w = this.wire(e.wire);
      const hole = holeNear({ x: e.at.x + dx, y: e.at.y + dy });
      if (w) w[e.end] = hole ? { type: "hole", hole } : e.was;
    }
    this.notify(false);
  }

  /** Moves a part to (x, y). Call checkpoint() first and endMove() at the end. */
  movePart(id: string, x: number, y: number): void {
    const p = this.part(id);
    if (!p) return;
    p.x = x;
    p.y = y;
    this.notify(false);
  }

  endMove(): void {
    this.changed();
  }

  /** Moves every part onto the grid (or into holes) in one undo step.
   *  Returns how many parts moved. */
  snapAll(snap: (p: PlacedPart) => Point): number {
    const moves = this.project.parts
      .map((p) => ({ p, s: snap(p) }))
      .filter(({ p, s }) => Math.abs(s.x - p.x) > 1e-6 || Math.abs(s.y - p.y) > 1e-6);
    if (!moves.length) return 0;
    this.checkpoint();
    for (const { p, s } of moves) {
      p.x = s.x;
      p.y = s.y;
    }
    this.changed();
    return moves.length;
  }

  private resnap(p: PlacedPart, snap?: (p: PlacedPart) => Point): void {
    if (!snap) return;
    const s = snap(p);
    p.x = s.x;
    p.y = s.y;
  }

  // ---------- Turning and mirroring ----------

  /** The point a group turns or mirrors about: the middle of its parts, moved
   *  to where a quarter turn keeps every pin on the 0.1 inch grid of the holes. */
  private pivot(parts: PlacedPart[]): Point {
    const cs = parts.flatMap((p) => {
      const def = this.defs.get(p.kind);
      return def ? [partCentre(p, def)] : [];
    });
    const mid = (v: number[]): number => (Math.min(...v) + Math.max(...v)) / 2;
    const c = { x: mid(cs.map((q) => q.x)), y: mid(cs.map((q) => q.y)) };
    const near = (o: number): Point => ({ x: Math.round((c.x - o) / 10) * 10 + o, y: Math.round((c.y - o) / 10) * 10 + o });
    const a = near(4);
    const b = near(9);
    return Math.hypot(a.x - c.x, a.y - c.y) <= Math.hypot(b.x - c.x, b.y - c.y) ? a : b;
  }

  /** Changes the selected parts together: `at` moves their centres and `turn`
   *  changes each part. Wires with both ends on them keep their shape. */
  private transformGroup(parts: PlacedPart[], at: (q: Point, c: Point) => Point, turn: (p: PlacedPart) => void): void {
    const c = this.pivot(parts);
    for (const p of parts) {
      const def = this.defs.get(p.kind);
      if (!def) continue;
      const m = at(partCentre(p, def), c);
      p.x = m.x - def.width / 2;
      p.y = m.y - def.height / 2;
      turn(p);
    }
    const ids = new Set(parts.map((p) => p.id));
    const on = (e: Endpoint): boolean => e.type === "pin" && ids.has(e.part);
    for (const w of this.project.wires) if (on(w.from) && on(w.to)) w.points = w.points.map((q) => at(q, c));
  }

  /** Turns the selected parts by `degrees` (clockwise is positive): one part
   *  about its own centre, several about the middle of the group. `snap` may
   *  move a single part so its pins land in holes again. */
  rotateSelected(degrees: number, snap?: (p: PlacedPart) => Point): boolean {
    const parts = this.selectedParts().filter((p) => p.props.locked !== "1");
    const one = parts[0];
    if (!one || !Number.isFinite(degrees)) return false;
    this.checkpoint();
    if (parts.length === 1) {
      one.rotation = normaliseAngle(one.rotation + degrees);
      this.resnap(one, snap);
    } else {
      const t = (degrees * Math.PI) / 180;
      const cos = Math.cos(t);
      const sin = Math.sin(t);
      const r3 = (v: number): number => Math.round(v * 1000) / 1000;
      this.transformGroup(
        parts,
        (q, c) => ({ x: r3(c.x + (q.x - c.x) * cos - (q.y - c.y) * sin), y: r3(c.y + (q.x - c.x) * sin + (q.y - c.y) * cos) }),
        (p) => (p.rotation = normaliseAngle(p.rotation + degrees)),
      );
    }
    this.changed();
    return true;
  }

  /** Sets an exact angle for one part. */
  setRotation(id: string, degrees: number, snap?: (p: PlacedPart) => Point): PlacedPart | null {
    const p = this.part(id);
    if (!p || !Number.isFinite(degrees)) return null;
    this.checkpoint();
    p.rotation = normaliseAngle(degrees);
    this.resnap(p, snap);
    this.changed();
    return p;
  }

  /** Mirrors the selected parts as seen on screen, left-right or top-bottom. */
  flipSelected(axis: "h" | "v", snap?: (p: PlacedPart) => Point): boolean {
    const parts = this.selectedParts().filter((p) => p.props.locked !== "1");
    const one = parts[0];
    if (!one) return false;
    this.checkpoint();
    // A mirror on screen is the same as mirroring the part and turning it the other way.
    const turn = (p: PlacedPart): void => {
      if (axis === "h") p.flipH = !p.flipH;
      else p.flipV = !p.flipV;
      p.rotation = normaliseAngle(-p.rotation);
    };
    if (parts.length === 1) {
      turn(one);
      this.resnap(one, snap);
    } else this.transformGroup(parts, (q, c) => (axis === "h" ? { x: 2 * c.x - q.x, y: q.y } : { x: q.x, y: 2 * c.y - q.y }), turn);
    this.changed();
    return true;
  }

  // ---------- Settings ----------

  /** Sets several settings in one undo step; null removes a setting. */
  setProps(id: string, values: Record<string, string | null>): void {
    this.setPropsOf([[id, values]]);
  }

  /** Sets settings of several parts in one undo step; null removes a setting. */
  setPropsOf(list: Array<[string, Record<string, string | null>]>): void {
    const found = list.flatMap(([id, values]) => {
      const p = this.part(id);
      return p ? [{ p, values }] : [];
    });
    if (!found.length) return;
    this.checkpoint();
    for (const { p, values } of found) {
      for (const [k, v] of Object.entries(values)) {
        if (v === null) delete p.props[k];
        else p.props[k] = v;
      }
    }
    this.changed();
  }

  /** Changes a setting. With record = false (while a slider is dragged) call
   *  checkpoint() first and endMove() at the end. */
  setProp(id: string, name: string, value: string, record = true): void {
    const p = this.part(id);
    if (!p || p.props[name] === value) return;
    if (record) this.checkpoint();
    p.props[name] = value;
    if (record) this.changed();
    else this.notify(false);
  }

  /** Gives a part the student's own name; an empty name brings the normal one back. */
  setLabel(id: string, name: string): void {
    const p = this.part(id);
    const label = p ? this.ownName(p, name) : null;
    if (p && (p.props.label ?? null) !== label) this.setProps(id, { label });
  }

  /** What to keep as the name of a part: null for the normal name. */
  ownName(p: PlacedPart, name: string): string | null {
    const text = name.replace(/\s+/g, " ").trim().slice(0, 40).trim();
    return text && text !== this.defaultLabel(p) ? text : null;
  }

  // ---------- Deleting, copying ----------

  /** Deletes everything selected: parts and breadboards with their wires.
   *  Returns what was deleted, in words. Undo brings it back. */
  deleteSelection(): string | null {
    const items = this.selected.filter((i) => this.exists(i));
    if (!items.length) return null;
    const what = this.describe(items);
    const gone = (t: ItemType): Set<string> => new Set(items.filter((i) => i.type === t).map((i) => i.id));
    const parts = gone("part");
    const wires = gone("wire");
    const boards = gone("breadboard");
    this.checkpoint();
    const loose = (e: Endpoint): boolean => (e.type === "pin" ? parts.has(e.part) : boards.has(splitHole(e.hole).board));
    this.project.parts = this.project.parts.filter((p) => !parts.has(p.id));
    this.project.breadboards = this.project.breadboards.filter((b) => !boards.has(b.id));
    this.project.wires = this.project.wires.filter((w) => !wires.has(w.id) && !loose(w.from) && !loose(w.to));
    this.selected = [];
    this.changed();
    return what;
  }

  /** Copies the selection, with the wires that join copied things. */
  copySelection(holeAt: (hole: string) => Point | null): Clip | null {
    const has = (t: ItemType, id: string): boolean => this.isSelected(t, id);
    const clip: Clip = {
      parts: structuredClone(this.selectedParts()),
      breadboards: structuredClone(this.project.breadboards.filter((b) => has("breadboard", b.id))),
      wires: [],
      holes: {},
    };
    const on = (e: Endpoint): boolean => (e.type === "pin" ? has("part", e.part) : has("breadboard", splitHole(e.hole).board));
    clip.wires = structuredClone(this.project.wires.filter((w) => has("wire", w.id) || (on(w.from) && on(w.to))));
    for (const w of clip.wires) {
      for (const e of [w.from, w.to]) {
        const at = e.type === "hole" ? holeAt(e.hole) : null;
        if (e.type === "hole" && at) clip.holes[e.hole] = at;
      }
    }
    return clip.parts.length || clip.wires.length || clip.breadboards.length ? clip : null;
  }

  /** Puts copied things on the workspace, (dx, dy) from where they were, and
   *  selects them. A wire that has nothing to plug into is left out. */
  paste(clip: Clip, dx: number, dy: number, holeNear: (at: Point) => string | null): Item[] {
    this.checkpoint();
    const items: Item[] = [];
    const boards = new Map<string, string>();
    const parts = new Map<string, string>();
    for (const b of clip.breadboards) {
      const id = this.nextBoardId();
      boards.set(b.id, id);
      this.project.breadboards.push({ ...b, id, x: b.x + dx, y: b.y + dy });
      items.push({ type: "breadboard", id });
    }
    for (const p of clip.parts) {
      const id = this.nextId(p.kind);
      parts.set(p.id, id);
      const copy = structuredClone(p);
      // Two parts do not have the same name; what was cut keeps its own.
      if (this.project.parts.some((q) => q.props.label === copy.props.label)) delete copy.props.label;
      this.project.parts.push({ ...copy, id, x: p.x + dx, y: p.y + dy });
      items.push({ type: "part", id });
    }
    const end = (e: Endpoint): Endpoint | null => {
      if (e.type === "pin") {
        const part = parts.get(e.part);
        return part ? { ...e, part } : null;
      }
      const { board, hole } = splitHole(e.hole);
      const to = boards.get(board);
      if (to) return { type: "hole", hole: holeName(to, hole) };
      const at = clip.holes[e.hole];
      const near = at ? holeNear({ x: at.x + dx, y: at.y + dy }) : null;
      return near ? { type: "hole", hole: near } : null;
    };
    for (const w of clip.wires) {
      const from = end(w.from);
      const to = end(w.to);
      if (!from || !to || sameEnd(from, to)) continue;
      const id = this.nextWireId();
      this.project.wires.push({ ...w, id, from, to, points: w.points.map((q) => ({ x: q.x + dx, y: q.y + dy })) });
      items.push({ type: "wire", id });
    }
    this.selected = items;
    this.changed();
    return items;
  }

  /** Draws parts above (front) or below (back) the others. */
  reorderSelected(toFront: boolean): void {
    const ids = new Set(this.selectedParts().map((p) => p.id));
    if (!ids.size) return;
    this.checkpoint();
    const chosen = this.project.parts.filter((p) => ids.has(p.id));
    const rest = this.project.parts.filter((p) => !ids.has(p.id));
    this.project.parts = toFront ? [...rest, ...chosen] : [...chosen, ...rest];
    this.changed();
  }

  // ---------- Legs and wires ----------

  /** Replaces one bendable leg (bend points then the end), or puts it back to normal
   *  with null. Call checkpoint() first and endMove() at the end when dragging. */
  setLegs(id: string, pin: string, points: Point[] | null, record = true): void {
    const p = this.part(id);
    if (!p) return;
    if (record) this.checkpoint();
    const legs = { ...(p.legs ?? {}) };
    if (points && points.length) legs[pin] = points;
    else delete legs[pin];
    if (Object.keys(legs).length) p.legs = legs;
    else delete p.legs;
    if (record) this.changed();
    else this.notify(false);
  }

  /** Gives a part a new place and new legs together; null for legs of normal shape. */
  reshape(id: string, to: Point, legs: Record<string, Point[]> | null): void {
    const p = this.part(id);
    if (!p) return;
    this.checkpoint();
    p.x = to.x;
    p.y = to.y;
    if (legs) p.legs = legs;
    else delete p.legs;
    this.changed();
  }

  /** Gives every leg of a part its normal shape again. */
  resetLegs(id: string): void {
    const p = this.part(id);
    if (!p?.legs) return;
    this.checkpoint();
    delete p.legs;
    this.changed();
  }

  /** Colours the selected wires. */
  setWireColor(ids: string[], color: string): void {
    const list = ids.flatMap((id) => this.wire(id) ?? []).filter((w) => w.color !== color);
    if (!list.length) return;
    this.checkpoint();
    for (const w of list) w.color = color;
    this.changed();
  }

  /** Replaces a wire's bend points. Call checkpoint() first when dragging. */
  setWirePoints(id: string, points: Point[], record = true): void {
    const w = this.wire(id);
    if (!w) return;
    if (record) this.checkpoint();
    w.points = points;
    if (record) this.changed();
    else this.notify(false);
  }

  setWireCurved(ids: string[], curved: boolean): void {
    const list = ids.flatMap((id) => this.wire(id) ?? []).filter((w) => w.curved !== curved);
    if (!list.length) return;
    this.checkpoint();
    for (const w of list) w.curved = curved;
    this.changed();
  }

  /** Moves one end of a wire to another hole or pin. False if it stays as it was. */
  setWireEnd(id: string, end: "from" | "to", e: Endpoint): boolean {
    const w = this.wire(id);
    if (!w) return false;
    const other = end === "from" ? w.to : w.from;
    if (sameEnd(other, e) || sameEnd(w[end], e)) return false;
    this.checkpoint();
    w[end] = e;
    this.changed();
    return true;
  }

  // ---------- Breadboards ----------

  /** Changes the size of a breadboard. Wire ends in holes the new size does
   *  not have are left loose, as before (Undo brings the old size back). */
  setBreadboardKind(id: string, kind: BreadboardKind): void {
    const b = this.breadboard(id);
    if (!b || b.kind === kind || kind === "none") return;
    this.checkpoint();
    b.kind = kind;
    this.changed();
  }

  /** View > Breadboard: changes the selected breadboard, or the only one, or
   *  puts one on an empty workspace. */
  setBreadboard(kind: BreadboardKind): void {
    const sel = this.selection?.type === "breadboard" ? this.breadboard(this.selection.id) : undefined;
    const b = sel ?? (this.project.breadboards.length === 1 ? this.project.breadboards[0] : undefined);
    if (b) this.setBreadboardKind(b.id, kind);
    else if (this.project.breadboards.length === 0) this.addBreadboard(kind, 0, 0);
  }

  /** Removes a breadboard and the wires plugged into its holes. The parts on
   *  it stay where they are. */
  deleteBreadboard(id: string): string | null {
    if (!this.breadboard(id)) return null;
    this.selected = [{ type: "breadboard", id }];
    return this.deleteSelection();
  }
}
