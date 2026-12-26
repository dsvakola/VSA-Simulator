// What is on the screen: the circuit, the code or both side by side, the
// Parts bin and Inspector on the right, and presentation mode.
import { $, dragEdge, saved } from "./shell";

export type View = "circuit" | "code" | "split";
export type Pane = "circuit" | "code";
export type Dock = "parts" | "inspector";

const DOCK_WIDTH = 330;
/** Below this width of the work area the two views do not fit side by side. */
const SPLIT_MIN = 900;

export interface LayoutHooks {
  /** The view changed. */
  onView: (view: View) => void;
  setFullscreen: (on: boolean) => Promise<void>;
  serialShown: () => boolean;
  showSerial: (on: boolean) => void;
}

export class Layout {
  view: View = "circuit";
  private last: Pane = "circuit";
  /** What was shown before presentation mode, to put back afterwards. */
  private before: { parts: boolean; inspector: boolean; serial: boolean } | null = null;

  constructor(private readonly hooks: LayoutHooks) {
    const views = $("#views");
    const dock = $("#dock");
    for (const [sel, pane] of [["#workspace", "circuit"], ["#code-view", "code"]] as const) {
      for (const ev of ["pointerdown", "focusin"]) $(sel).addEventListener(ev, () => (this.last = pane), true);
    }
    const share = (v: number): void => {
      const s = Math.min(0.8, Math.max(0.2, v));
      views.style.setProperty("--split", `${s * 100}%`);
      saved.set("splitShare", s);
    };
    share(saved.get("splitShare") ?? 0.5);
    dragEdge(
      $("#split-grip"),
      (e) => {
        const r = views.getBoundingClientRect();
        share((e.clientX - r.left) / r.width);
      },
      () => share(0.5),
    );
    const width = (v: number): void => {
      const w = Math.min(Math.max(240, v), Math.max(240, Math.min(560, window.innerWidth * 0.45)));
      $("#app").style.setProperty("--dock-w", `${w}px`);
      saved.set("dockWidth", w);
    };
    width(saved.get("dockWidth") ?? DOCK_WIDTH);
    dragEdge($("#dock-grip"), (e) => width(window.innerWidth - e.clientX), () => width(DOCK_WIDTH));
    const parts = (v: number): void => {
      const s = Math.min(0.85, Math.max(0.15, v));
      dock.style.setProperty("--parts", `${s * 100}%`);
      saved.set("partsShare", s);
    };
    parts(saved.get("partsShare") ?? 0.56);
    dragEdge(
      $("#panel-grip"),
      (e) => {
        const r = dock.getBoundingClientRect();
        parts((e.clientY - r.top) / r.height);
      },
      () => parts(0.56),
    );
    $("#tab-circuit").addEventListener("click", () => this.show("circuit"));
    $("#tab-code").addEventListener("click", () => this.show("code"));
    $("#tab-split").addEventListener("click", () => this.show("split"));
    $("#btn-parts-close").addEventListener("click", () => this.toggleDock("parts", false));
    $("#btn-inspector-close").addEventListener("click", () => this.toggleDock("inspector", false));
    this.show("circuit");
  }

  /** The pane the student works in: Undo, Copy, Delete and so on go there. */
  get pane(): Pane {
    return this.view === "split" ? this.last : this.view;
  }

  get codeShown(): boolean {
    return this.view !== "circuit";
  }

  show(view: View): void {
    this.view = view;
    for (const v of ["circuit", "code", "split"] as const) {
      const on = v === view;
      const tab = $(`#tab-${v}`);
      tab.classList.toggle("active", on);
      tab.setAttribute("aria-selected", String(on));
      document.body.classList.toggle(`view-${v}`, on);
    }
    this.hooks.onView(view);
  }

  /** The simulation starts: the circuit must be seen, and the code stays
   *  beside it when there is room. */
  showCircuit(): void {
    if (this.view === "code") this.show($("#stage").clientWidth >= SPLIT_MIN ? "split" : "circuit");
  }

  /** The code must be seen (a mistake was found, or a board was double-clicked). */
  showCode(): void {
    if (this.view === "circuit") this.show("code");
    this.last = "code";
  }

  dockShown(name: Dock): boolean {
    return !document.body.classList.contains(`no-${name}`);
  }

  toggleDock(name: Dock, on = !this.dockShown(name)): void {
    document.body.classList.toggle(`no-${name}`, !on);
    document.body.classList.toggle("no-dock", !this.dockShown("parts") && !this.dockShown("inspector"));
  }

  get presenting(): boolean {
    return this.before !== null;
  }

  /** Full screen with only the circuit, for the classroom projector. */
  async present(on = !this.presenting): Promise<void> {
    if (on === this.presenting) return;
    const was = this.before ?? { parts: this.dockShown("parts"), inspector: this.dockShown("inspector"), serial: this.hooks.serialShown() };
    this.before = on ? was : null;
    document.body.classList.toggle("presenting", on);
    this.toggleDock("parts", !on && was.parts);
    this.toggleDock("inspector", !on && was.inspector);
    this.hooks.showSerial(!on && was.serial);
    await this.hooks.setFullscreen(on);
  }
}
