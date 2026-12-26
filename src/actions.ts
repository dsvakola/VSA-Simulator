// What the toolbar buttons, menus and keys do. Undo, Copy, Delete and so on
// work on the circuit or on the code, wherever the student works at the moment.
import type { PlacedPart } from "./api";
import type { App } from "./app";
import { runsCode } from "./code";
import type { Point } from "./geometry";
import { BREADBOARDS } from "./prefs";
import { askForm, askNumber } from "./ui/confirm";
import type { Dock } from "./ui/layout";
import { setStatus } from "./ui/shell";
import { hasTag } from "./ui/tags";
import { colorName } from "./ui/wires";

export class Actions {
  constructor(private readonly app: Omit<App, "actions">) {}

  private readonly snap = (p: PlacedPart): Point => this.app.workspace.snapPart(p);

  /** The keyboard and the Edit menu work on the code, not on the circuit. */
  get inCode(): boolean {
    return this.app.layout.pane === "code";
  }

  // ---------- Edit ----------

  undo(): void {
    if (this.inCode) this.app.codeView.undo();
    else setStatus(this.app.editor.undo() ? "Undone. Ctrl+Y does it again." : "Nothing to undo.");
  }

  redo(): void {
    if (this.inCode) this.app.codeView.redo();
    else setStatus(this.app.editor.redo() ? "Done again." : "Nothing to redo.");
  }

  cut(): void {
    if (this.inCode) this.app.codeView.cut();
    else this.app.workspace.cut();
  }

  copy(): void {
    if (this.inCode) this.app.codeView.copy();
    else this.app.workspace.copy();
  }

  paste(inPlace = false): void {
    if (this.inCode) this.app.codeView.paste();
    else this.app.workspace.paste(inPlace);
  }

  duplicate(): void {
    this.app.workspace.duplicate();
  }

  remove(): void {
    const what = this.app.editor.deleteSelection();
    if (what) setStatus(`${what} deleted. Ctrl+Z brings ${what.includes(" and ") || /^\d/.test(what) ? "them" : "it"} back.`);
  }

  selectAll(): void {
    if (this.inCode) this.app.codeView.selectAll();
    else {
      this.app.editor.selectAll();
      setStatus(`${this.app.editor.describe()} selected.`);
    }
  }

  /** Ctrl+F: finds text in the code, or a part in the Parts bin. */
  find(): void {
    if (this.inCode) this.app.codeView.find();
    else {
      this.app.layout.toggleDock("parts", true);
      this.app.bin.focusSearch();
    }
  }

  setAlign(on: boolean): void {
    this.app.prefs.update({ alignToGrid: on });
    if (on) {
      const n = this.app.editor.snapAll(this.snap);
      setStatus(n ? `Align to grid is on: ${n} part${n === 1 ? "" : "s"} moved onto the grid. Ctrl+Z puts ${n === 1 ? "it" : "them"} back.` : "Align to grid is on.");
    } else setStatus("Align to grid is off: parts move freely. Their pins only connect when they sit exactly on a hole or pin.");
  }

  // ---------- Parts ----------

  rotate(degrees: number): void {
    const { editor, workspace } = this.app;
    if (workspace.turning(() => editor.rotateSelected(degrees, this.snap))) setStatus(`${editor.describe()} turned by ${Math.abs(degrees)}° ${degrees < 0 ? "anticlockwise" : "clockwise"}.`);
    else this.nothingToTurn();
  }

  flip(axis: "h" | "v"): void {
    const { editor, workspace } = this.app;
    if (workspace.turning(() => editor.flipSelected(axis, this.snap))) setStatus(`${editor.describe()} mirrored ${axis === "h" ? "left to right" : "top to bottom"}.`);
    else this.nothingToTurn();
  }

  private nothingToTurn(): void {
    const locked = this.app.editor.selectedParts().length > 0;
    setStatus(locked ? "This part is locked in place. Right-click it and choose Unlock." : "Select a part first: click it.", "warn");
  }

  async setAngle(): Promise<void> {
    const p = this.app.editor.selectedParts()[0];
    if (!p) return;
    const v = await askNumber("Set angle", "Clockwise angle", p.rotation, "°");
    if (v !== null) this.turnTo(p.id, v);
  }

  /** Turns one part to an angle. */
  turnTo(id: string, degrees: number): void {
    const { editor, workspace } = this.app;
    workspace.turning(() => editor.setRotation(id, degrees, this.snap) !== null);
  }

  /** F2: writes in the label of the selected part, or labels several parts. */
  label(): void {
    const { editor, layout, workspace } = this.app;
    const parts = editor.selectedParts();
    const p = parts[0];
    if (!p) setStatus("Select a part first: click it. Then press F2 to write its label.", "warn");
    else if (parts.length > 1) this.labelParts(parts);
    else {
      if (layout.view === "code") layout.show("circuit");
      workspace.editTag(p.id);
    }
  }

  /** Puts a label with its name beside every part that has none. */
  labelAll(): void {
    this.labelParts(this.app.editor.project.parts);
  }

  private labelParts(parts: PlacedPart[]): void {
    const n = this.app.workspace.addTags(parts);
    setStatus(n ? `${n} label${n === 1 ? "" : "s"} added. Double-click a label to write in it.` : "These parts have labels already.");
  }

  /** Takes labels away. The parts keep their names. */
  unlabel(parts: PlacedPart[]): void {
    const list = parts.filter(hasTag);
    this.app.editor.setPropsOf(list.map((p) => [p.id, { tag: null }]));
    setStatus(`${list.length === 1 ? "Label" : `${list.length} labels`} removed.`);
  }

  /** Changes the colour or size of the labels of the selected parts. */
  styleLabel(values: { tagColor?: string; tagSize?: string }): void {
    const { editor } = this.app;
    editor.setPropsOf(editor.selectedParts().filter(hasTag).map((p) => [p.id, values]));
  }

  lock(on: boolean): void {
    const { editor } = this.app;
    editor.setLocked(editor.selected, on);
    setStatus(on ? `${editor.describe()} locked in place: the mouse cannot move it.` : `${editor.describe()} can move again.`);
  }

  /** Shows a board's code. */
  editCode(id: string): void {
    const { codeView, layout, editor } = this.app;
    if (!runsCode(editor.part(id)?.kind ?? "")) return;
    codeView.select(id);
    if (layout.codeShown) codeView.render();
    layout.showCode();
    codeView.focus();
  }

  /** The settings of the variable DC supply. */
  async supply(id: string): Promise<void> {
    const { editor } = this.app;
    const p = editor.part(id);
    if (!p) return;
    const f = await askForm(
      editor.label(p),
      [
        { id: "volts", label: "Voltage", type: "number", value: p.props.volts ?? "5", min: 0, max: 30, step: 0.1, unit: "V", hint: "0 to 30 V. Logic ICs (74xx) and 5 V modules need 5 V." },
        {
          id: "current",
          label: "Current limit",
          type: "number",
          value: p.props.current ?? "1",
          min: 0.01,
          max: 5,
          step: 0.01,
          unit: "A",
          hint: "0.01 to 5 A. Above this the supply holds the current and the CC light comes on.",
        },
      ],
      "Apply",
    );
    if (!f) return;
    const clamp = (x: unknown, lo: number, hi: number, d: number): string => {
      const n = Number(x);
      return String(Number.isFinite(n) ? Math.min(hi, Math.max(lo, n)) : d);
    };
    const volts = clamp(f.volts, 0, 30, 5);
    const current = clamp(f.current, 0.01, 5, 1);
    editor.setProps(id, { volts, current });
    setStatus(`${editor.label(p)} set to ${volts} V, limit ${current} A.`);
  }

  // ---------- Wires ----------

  /** Colours the selected wires; with none selected, the wires to come. */
  wireColor(color: string): void {
    const { workspace, editor } = this.app;
    workspace.wireColor = color;
    const wires = editor.selectedWires();
    if (wires.length) editor.setWireColor(wires.map((w) => w.id), color);
    setStatus(`${wires.length ? "Wire colour" : "New wires"}: ${colorName(color).toLowerCase()}.`);
  }

  // ---------- Window ----------

  async present(on?: boolean): Promise<void> {
    const { layout } = this.app;
    await layout.present(on);
    setStatus(layout.presenting ? "Presentation mode: press F11 or Esc to come back." : "Presentation mode off.");
  }

  toggleDock(name: Dock): void {
    this.app.layout.toggleDock(name);
  }

  async preferences(): Promise<void> {
    const { prefs } = this.app;
    const p = prefs.value;
    const f = await askForm(
      "Preferences",
      [
        { id: "alignToGrid", label: "Align to grid", type: "check", value: p.alignToGrid, hint: "Parts snap to the 0.1 inch grid and into breadboard holes." },
        { id: "autoWireColors", label: "Colour power wires", type: "check", value: p.autoWireColors, hint: "A wire from + (5V, 3V3, VCC) is red and a wire from − (GND) is black." },
        { id: "curvyWires", label: "Curvy wires", type: "check", value: p.curvyWires, hint: "New wires are drawn as smooth curves instead of straight lines." },
        { id: "showGrid", label: "Show grid", type: "check", value: p.showGrid },
        { id: "buzzerSound", label: "Buzzer sound", type: "check", value: p.buzzerSound },
        { id: "startCard", label: "Start here card", type: "check", value: p.startCard, hint: "The first steps, shown in a new, empty circuit." },
        { id: "breadboard", label: "Breadboard for new projects", type: "select", value: p.breadboard, options: BREADBOARDS.map(([k, n]) => [k, n.split(" (")[0] ?? n]) },
      ],
      "Save",
    );
    if (!f) return;
    const align = f.alignToGrid === true;
    const wasAligned = p.alignToGrid;
    prefs.update({
      autoWireColors: f.autoWireColors === true,
      curvyWires: f.curvyWires === true,
      showGrid: f.showGrid === true,
      buzzerSound: f.buzzerSound === true,
      startCard: f.startCard === true,
      breadboard: BREADBOARDS.find(([k]) => k === f.breadboard)?.[0] ?? p.breadboard,
    });
    if (align !== wasAligned) this.setAlign(align);
    else setStatus("Preferences saved.");
  }
}
