// The open project and everything that changes it: adding, moving, rotating
// and deleting parts and wires, with undo and redo.
import {
  errorText,
  getConnections,
  type BreadboardKind,
  type Connections,
  type Endpoint,
  type PartDef,
  type PlacedPart,
  type Project,
  type Wire,
} from "./api";
import { normaliseAngle, type Point } from "./geometry";

export type Selection = { type: "part"; id: string } | { type: "wire"; id: string } | null;

const HISTORY_LIMIT = 200;

/** Board settings that belong to the Code tab (kept when the circuit is undone). */
const CODE_PROPS = ["code", "codeLang"];

export const newProject = (): Project => ({ format: 2, breadboard: "half", parts: [], wires: [] });

const DEFAULT_PROPS: Record<string, Record<string, string>> = {
  led: { color: "red" },
  resistor: { ohms: "220" },
};

export class Editor {
  project: Project = newProject();
  selection: Selection = null;
  connections: Connections | null = null;
  path: string | null = null;
  name = "Untitled";
  dirty = false;
  private undoStack: string[] = [];
  private redoStack: string[] = [];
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
      const c = await getConnections(this.project);
      if (ticket !== this.connectionsTicket) return;
      this.connections = c;
      for (const fn of this.listeners) fn();
    } catch (e) {
      this.onError(errorText(e));
    }
  }

  /** Saves the current state so the next change can be undone. */
  checkpoint(): void {
    this.undoStack.push(JSON.stringify(this.project));
    if (this.undoStack.length > HISTORY_LIMIT) this.undoStack.shift();
    this.redoStack = [];
  }

  /** Throws away the last checkpoint (used when a drag did not move anything). */
  dropCheckpoint(): void {
    this.undoStack.pop();
  }

  private changed(): void {
    this.dirty = true;
    this.notify();
  }

  get canUndo(): boolean {
    return this.undoStack.length > 0;
  }

  get canRedo(): boolean {
    return this.redoStack.length > 0;
  }

  undo(): void {
    const prev = this.undoStack.pop();
    if (prev === undefined) return;
    this.redoStack.push(JSON.stringify(this.project));
    this.restore(JSON.parse(prev) as Project);
  }

  redo(): void {
    const next = this.redoStack.pop();
    if (next === undefined) return;
    this.undoStack.push(JSON.stringify(this.project));
    this.restore(JSON.parse(next) as Project);
  }

  /** Goes back to a saved state. The code in the Code tab has its own undo, so
   *  undoing a change to the circuit keeps the code as it is now. */
  private restore(state: Project): void {
    for (const p of state.parts) {
      const now = this.part(p.id);
      if (!now) continue;
      for (const k of CODE_PROPS) {
        const v = now.props[k];
        if (v === undefined) delete p.props[k];
        else p.props[k] = v;
      }
    }
    this.project = state;
    this.selection = null;
    this.changed();
  }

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

  /** Called when another project is opened, before the views are redrawn. */
  onLoad: (() => void) | null = null;

  load(project: Project, path: string | null, name: string): void {
    this.onLoad?.();
    this.project = project;
    this.path = path;
    this.name = name;
    this.dirty = false;
    this.selection = null;
    this.undoStack = [];
    this.redoStack = [];
    this.notify();
  }

  markSaved(path: string, name: string): void {
    this.path = path;
    this.name = name;
    this.dirty = false;
    this.notify(false);
  }

  part(id: string): PlacedPart | undefined {
    return this.project.parts.find((p) => p.id === id);
  }

  wire(id: string): Wire | undefined {
    return this.project.wires.find((w) => w.id === id);
  }

  /** Name shown to students, for example "LED 2". */
  label(p: PlacedPart): string {
    const def = this.defs.get(p.kind);
    const n = p.id.match(/(\d+)$/)?.[1];
    return def ? (def.category === "boards" ? def.name : `${def.name} ${n ?? ""}`.trim()) : p.id;
  }

  private nextId(kind: string): string {
    let n = 1;
    const used = new Set(this.project.parts.map((p) => p.id));
    while (used.has(`${kind}${n}`)) n++;
    return `${kind}${n}`;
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
      flipH: false,
      flipV: false,
      props: { ...(DEFAULT_PROPS[kind] ?? {}), ...props },
    };
    this.project.parts.push(p);
    this.selection = { type: "part", id: p.id };
    this.changed();
    return p;
  }

  /** Moves a part during a drag. Call checkpoint() first and endMove() at the end. */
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

  /** Turns a part by `degrees` (clockwise is positive) about its centre.
   *  `snap` may move the part so its pins land in holes again. */
  rotatePart(id: string, degrees: number, snap?: (p: PlacedPart) => Point): PlacedPart | null {
    const p = this.part(id);
    if (!p || !Number.isFinite(degrees)) return null;
    this.checkpoint();
    p.rotation = normaliseAngle(p.rotation + degrees);
    this.resnap(p, snap);
    this.changed();
    return p;
  }

  /** Sets an exact angle. */
  setRotation(id: string, degrees: number, snap?: (p: PlacedPart) => Point): PlacedPart | null {
    const p = this.part(id);
    if (!p || !Number.isFinite(degrees)) return null;
    return this.rotatePart(id, normaliseAngle(degrees) - p.rotation, snap);
  }

  /** Mirrors a part as seen on screen, left-right or top-bottom. */
  flipPart(id: string, axis: "h" | "v", snap?: (p: PlacedPart) => Point): PlacedPart | null {
    const p = this.part(id);
    if (!p) return null;
    this.checkpoint();
    // A mirror on screen is the same as mirroring the part and turning it the other way.
    if (axis === "h") p.flipH = !p.flipH;
    else p.flipV = !p.flipV;
    p.rotation = normaliseAngle(-p.rotation);
    this.resnap(p, snap);
    this.changed();
    return p;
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

  /** Sets several settings in one undo step; null removes a setting. */
  setProps(id: string, values: Record<string, string | null>): void {
    const p = this.part(id);
    if (!p) return;
    this.checkpoint();
    for (const [k, v] of Object.entries(values)) {
      if (v === null) delete p.props[k];
      else p.props[k] = v;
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

  /** Deletes the selected part (with its wires) or wire. Undo brings it back. */
  deleteSelection(): string | null {
    const sel = this.selection;
    if (!sel) return null;
    this.checkpoint();
    let what: string | null = null;
    if (sel.type === "part") {
      const p = this.part(sel.id);
      what = p ? this.label(p) : null;
      this.project.parts = this.project.parts.filter((q) => q.id !== sel.id);
      const touches = (e: Endpoint): boolean => e.type === "pin" && e.part === sel.id;
      this.project.wires = this.project.wires.filter((w) => !touches(w.from) && !touches(w.to));
    } else {
      what = "Wire";
      this.project.wires = this.project.wires.filter((w) => w.id !== sel.id);
    }
    this.selection = null;
    this.changed();
    return what;
  }

  addWire(from: Endpoint, to: Endpoint, color: string, curved = false): void {
    this.checkpoint();
    let n = this.project.wires.length + 1;
    const used = new Set(this.project.wires.map((w) => w.id));
    while (used.has(`w${n}`)) n++;
    this.project.wires.push({ id: `w${n}`, from, to, color, points: [], curved });
    this.changed();
  }

  setWireColor(id: string, color: string): void {
    const w = this.wire(id);
    if (!w || w.color === color) return;
    this.checkpoint();
    w.color = color;
    this.changed();
  }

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

  /** Straightens every leg of a part. */
  resetLegs(id: string): void {
    const p = this.part(id);
    if (!p?.legs) return;
    this.checkpoint();
    delete p.legs;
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

  setWireCurved(id: string, curved: boolean): void {
    const w = this.wire(id);
    if (!w || w.curved === curved) return;
    this.checkpoint();
    w.curved = curved;
    this.changed();
  }

  /** Moves one end of a wire to another hole or pin. */
  setWireEnd(id: string, end: "from" | "to", e: Endpoint): void {
    const w = this.wire(id);
    if (!w) return;
    const other = end === "from" ? w.to : w.from;
    if (JSON.stringify(other) === JSON.stringify(e) || JSON.stringify(w[end]) === JSON.stringify(e)) return;
    this.checkpoint();
    w[end] = e;
    this.changed();
  }

  /** Puts a copy of the selected part next to it. */
  duplicateSelection(): PlacedPart | null {
    const sel = this.selection;
    const p = sel?.type === "part" ? this.part(sel.id) : undefined;
    if (!p) return null;
    this.checkpoint();
    const copy: PlacedPart = { ...p, id: this.nextId(p.kind), x: p.x + 30, y: p.y + 30, props: { ...p.props } };
    if (p.legs) copy.legs = Object.fromEntries(Object.entries(p.legs).map(([k, v]) => [k, v.map((q) => ({ ...q }))]));
    this.project.parts.push(copy);
    this.selection = { type: "part", id: copy.id };
    this.changed();
    return copy;
  }

  /** Draws a part above (front) or below (back) the others. */
  reorderPart(id: string, toFront: boolean): void {
    const i = this.project.parts.findIndex((p) => p.id === id);
    const p = this.project.parts[i];
    if (!p || (toFront ? i === this.project.parts.length - 1 : i === 0)) return;
    this.checkpoint();
    this.project.parts.splice(i, 1);
    if (toFront) this.project.parts.push(p);
    else this.project.parts.unshift(p);
    this.changed();
  }

  setBreadboard(kind: BreadboardKind): void {
    if (this.project.breadboard === kind) return;
    this.checkpoint();
    this.project.breadboard = kind;
    // Without a breadboard, wire ends left in its holes have nowhere to go.
    if (kind === "none") this.project.wires = this.project.wires.filter((w) => w.from.type !== "hole" && w.to.type !== "hole");
    this.changed();
  }

  select(sel: Selection): void {
    this.selection = sel;
    this.notify(false);
  }
}
