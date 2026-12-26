// The keyboard shortcuts, and the list of them in Help > Keyboard and mouse.
import type { App } from "../app";
import type { ControlPopup } from "./control";
import { showHelp } from "./help";
import { icons } from "./icons";
import { watchKeys, type Key } from "./keys";
import { menuOpen } from "./menu";
import { $, setStatus } from "./shell";

const LIST: Array<[string, Array<[string, string]>]> = [
  [
    "Circuit",
    [
      ["Drag from a hole, pin or leg", "Draw a wire (or click one end, then the other)"],
      ["Drag a wire", "Bend it; hold Shift for a right angle"],
      ["Double-click a wire", "Add a bend, or remove the bend under the pointer"],
      ["Alt + drag a leg", "Stretch its end to another hole, or bend its middle"],
      ["F2, or double-click a part", "Write a label beside it"],
      ["Shift + click, or draw a box", "Select several things"],
      ["Ctrl+A", "Select everything; then drag any of it to move it all"],
      ["Arrow keys", "Move the selection one hole (with Shift: five holes)"],
      ["]  or Ctrl+R", "Rotate right"],
      ["[  or Ctrl+Shift+R", "Rotate left"],
      ["Shift+\\", "Flip left to right"],
      ["Ctrl+X, Ctrl+C, Ctrl+V", "Cut, copy, paste"],
      ["Ctrl+D", "Duplicate"],
      ["Del", "Delete"],
      ["Ctrl+Z, Ctrl+Y", "Undo, redo"],
    ],
  ],
  [
    "Simulation",
    [
      ["F5", "Start or stop"],
      ["Hold a push button", "Press it"],
      ["Click a switch", "Flip it"],
      ["Click a knob or sensor", "Change it with a slider"],
      ["Point at a pin or hole", "Read its voltage"],
      ["Esc", "Stop, or cancel what the mouse is doing"],
    ],
  ],
  [
    "View",
    [
      ["Mouse wheel", "Zoom (touchpad: two fingers move, pinch zooms)"],
      ["Drag with the right button", "Move the view (also Space + drag)"],
      ["Ctrl+0", "Whole circuit"],
      ["Ctrl+Shift+0", "Real size"],
      ["Ctrl+1, Ctrl+2, Ctrl+3", "Breadboard, code, side by side"],
      ["Ctrl+Shift+M", "Serial Monitor"],
      ["F11", "Presentation mode"],
    ],
  ],
  [
    "Code",
    [
      ["Ctrl+Space", "Suggestions (Enter or Tab takes one)"],
      ["Ctrl+R", "Check the code for mistakes"],
      ["Ctrl+T", "Tidy the code"],
      ["Ctrl+F", "Find and replace"],
      ["Ctrl+/", "Comment lines in or out"],
      ["Tab, Shift+Tab", "Move lines right or left"],
      ["Ctrl + mouse wheel", "Text size"],
    ],
  ],
  [
    "Files and help",
    [
      ["Ctrl+N, Ctrl+O, Ctrl+S", "New, open, save"],
      ["Ctrl+Shift+S", "Save as"],
      ["Ctrl+Shift+O", "Examples"],
      ["Ctrl+E", "Export as picture"],
      ["Ctrl+F", "Find a part"],
      ["F1", "User Guide"],
    ],
  ],
];

export function showShortcuts(): void {
  const d = document.createElement("dialog");
  d.className = "keys";
  d.setAttribute("aria-label", "Keyboard and mouse");
  d.innerHTML = `
    <div class="help-bar"><strong>Keyboard and mouse</strong><button class="icon-btn" aria-label="Close" title="Close (Esc)">${icons.close}</button></div>
    <div class="keys-body">${LIST.map(
      ([title, rows]) => `<section><h3>${title}</h3><dl>${rows.map(([k, what]) => `<dt>${k}</dt><dd>${what}</dd>`).join("")}</dl></section>`,
    ).join("")}</div>`;
  d.querySelector("button")?.addEventListener("click", () => d.close());
  d.addEventListener("click", (e) => {
    if (e.target === d) d.close();
  });
  d.addEventListener("close", () => d.remove());
  document.body.appendChild(d);
  d.showModal();
}

/** Connects the keys. */
export function installKeys(app: App, controls: ControlPopup): void {
  const { actions, editor, files, layout, serial, sim, workspace } = app;

  /** Keys that work everywhere, also while typing. */
  const always: Record<string, () => void> = {
    f1: () => showHelp((m) => setStatus(m, "error")),
    f5: () => sim.toggle(),
    f11: () => void actions.present(),
    "ctrl+s": () => void files.save(false),
    "ctrl+shift+s": () => void files.save(true),
    "ctrl+o": () => void files.open(),
    "ctrl+shift+o": () => files.browseExamples(),
    "ctrl+n": () => void files.fresh(),
    "ctrl+w": () => void files.fresh(true),
    "ctrl+e": () => void files.exportPicture(),
    "ctrl+,": () => void actions.preferences(),
    "ctrl+shift+m": () => serial.toggle(),
    "ctrl+1": () => layout.show("circuit"),
    "ctrl+2": () => layout.show("code"),
    "ctrl+3": () => layout.show("split"),
  };
  /** Keys of the Edit menu: for the circuit or for the code. */
  const editing: Record<string, () => void> = {
    "ctrl+z": () => actions.undo(),
    "ctrl+y": () => actions.redo(),
    "ctrl+shift+z": () => actions.redo(),
    "ctrl+x": () => actions.cut(),
    "ctrl+c": () => actions.copy(),
    "ctrl+v": () => actions.paste(),
    "ctrl+a": () => actions.selectAll(),
    "ctrl+f": () => actions.find(),
  };
  const code: Record<string, () => void> = {
    "ctrl+r": () => void sim.check(),
    "ctrl+t": () => app.codeView.tidy(),
  };
  const circuit: Record<string, () => void> = {
    r: () => actions.rotate(90),
    "ctrl+r": () => actions.rotate(90),
    "]": () => actions.rotate(90),
    "ctrl+alt+]": () => actions.rotate(90),
    "ctrl+shift+r": () => actions.rotate(-90),
    "[": () => actions.rotate(-90),
    "ctrl+alt+[": () => actions.rotate(-90),
    "ctrl+alt+r": () => actions.rotate(45),
    f2: () => actions.label(),
    "|": () => actions.flip("h"),
    "ctrl+alt+|": () => actions.flip("h"),
    "ctrl+shift+v": () => actions.paste(true),
    "ctrl+d": () => actions.duplicate(),
    delete: () => actions.remove(),
    backspace: () => actions.remove(),
    "ctrl+=": () => workspace.zoomBy(1.25),
    "ctrl++": () => workspace.zoomBy(1.25),
    "ctrl+-": () => workspace.zoomBy(0.8),
    "ctrl+0": () => workspace.fit(),
    "ctrl+shift+0": () => workspace.actualSize(),
  };
  const arrows: Record<string, [number, number]> = { arrowleft: [-1, 0], arrowright: [1, 0], arrowup: [0, -1], arrowdown: [0, 1] };

  /** Esc: first the mouse action, then the simulation, then the rest. */
  const escape = (k: Key): boolean => {
    if (k.inCode) return false;
    if (workspace.cancel() || controls.close()) return true;
    if (sim.running || sim.building) sim.stop();
    else if (k.typing && k.event.target instanceof HTMLElement) k.event.target.blur();
    else if (layout.presenting) void actions.present(false);
    else if (editor.selected.length) {
      editor.select(null);
      setStatus("Ready.");
    } else return false;
    return true;
  };

  const act = (k: Key): boolean => {
    const run = (f: (() => void) | undefined): boolean => {
      if (!f) return false;
      f();
      return true;
    };
    const everywhere = always[k.name];
    if (everywhere) {
      // What is being typed counts: leaving the box takes its value over.
      if (k.typing && !k.inCode && document.activeElement instanceof HTMLElement) document.activeElement.blur();
      everywhere();
      return true;
    }
    if (k.name === "escape") return escape(k);
    if (k.inCode) return run(code[k.name]);
    if (k.typing) return false;
    // Text marked in the Serial Monitor is copied as text.
    const marked = document.getSelection();
    if (k.name === "ctrl+c" && marked && !marked.isCollapsed) return false;
    if (run(editing[k.name])) return true;
    if (actions.inCode) return run(code[k.name]);
    const way = arrows[k.name.replace("shift+", "")];
    if (way) return workspace.nudge(way[0], way[1], k.event.shiftKey);
    if (k.name === "space" && !(k.event.target instanceof Element && k.event.target.closest("button, a"))) {
      workspace.setSpace(true);
      return true;
    }
    return run(circuit[k.name]);
  };

  watchKeys(act, () => menuOpen() || document.querySelector("dialog[open]") !== null);
  document.addEventListener("keyup", (e) => {
    if (e.key === " ") workspace.setSpace(false);
  });
  window.addEventListener("blur", () => workspace.setSpace(false));
  // The program has its own right-click menus.
  document.addEventListener("contextmenu", (e) => e.preventDefault());
  $("#tb-rot-left").addEventListener("click", () => actions.rotate(-90));
  $("#tb-rot-right").addEventListener("click", () => actions.rotate(90));
  $("#tb-flip-h").addEventListener("click", () => actions.flip("h"));
  $("#tb-flip-v").addEventListener("click", () => actions.flip("v"));
  $("#tb-label").addEventListener("click", () => actions.label());
  $("#tb-delete").addEventListener("click", () => actions.remove());
  $("#tb-zoom-in").addEventListener("click", () => workspace.zoomBy(1.25));
  $("#tb-zoom-out").addEventListener("click", () => workspace.zoomBy(0.8));
  $("#tb-fit").addEventListener("click", () => workspace.fit());
  $("#tb-actual").addEventListener("click", () => workspace.actualSize());
  $("#btn-serial-open").addEventListener("click", () => serial.show(true));
}
