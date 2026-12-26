// The fixed parts of the window: menu bar, tabs, work area, docks, toolbar
// and status bar. The other modules fill them in.
import { icons } from "./icons";

export function $<T extends HTMLElement = HTMLElement>(selector: string): T {
  const node = document.querySelector<T>(selector);
  if (!node) throw new Error(`Missing element ${selector}`);
  return node;
}

const tb = (id: string, icon: string, label: string, title: string): string =>
  `<button class="tb-btn" id="${id}" title="${title}">${icon}<span>${label}</span></button>`;

export function buildShell(): void {
  $("#app").innerHTML = `
    <nav class="menubar" id="menubar" aria-label="Menu"></nav>
    <div class="tabbar" role="tablist" aria-label="View">
      <button class="tab" id="tab-circuit" role="tab" title="The circuit (Ctrl+1)">${icons.breadboard}<span>Breadboard</span></button>
      <button class="tab" id="tab-code" role="tab" title="The code of the boards (Ctrl+2)">${icons.code}<span>Code</span></button>
      <button class="tab" id="tab-split" role="tab" title="Circuit and code side by side (Ctrl+3)">${icons.split}<span>Side by side</span></button>
      <span class="spacer"></span>
      <span class="tab-project" id="project-name">Untitled</span>
    </div>
    <main class="stage" id="stage">
      <div class="build-card" id="build-card" role="status" aria-live="polite" hidden>
        <span class="build-spin" aria-hidden="true"></span>
        <div class="build-info"><b id="build-title">Building the code</b><span id="build-step">Starting…</span>
          <div class="build-bar indeterminate" id="build-bar"><i id="build-fill"></i></div></div>
        <button class="btn small" id="build-stop" title="Stop building (F5)">Stop</button>
      </div>
      <div class="views" id="views">
        <div class="workspace" id="workspace">
          <div class="sim-banner" id="sim-banner" hidden></div>
          <div class="start-note" id="start-note" hidden></div>
          <div class="empty-note">No project is open.<br/>Use <b>File &gt; New</b> (Ctrl+N) or <b>File &gt; Open</b> (Ctrl+O).</div>
        </div>
        <div class="split-grip" id="split-grip" title="Drag to share the space (double-click: half each)"></div>
        <div class="code-view" id="code-view"></div>
      </div>
      <section class="serial" id="serial"></section>
    </main>
    <aside class="dock" id="dock">
      <div class="dock-grip" id="dock-grip" title="Drag to change the width (double-click: normal width)"></div>
      <section class="dock-panel parts-panel">
        <div class="dock-title">Parts<button class="dock-close" id="btn-parts-close" title="Hide the Parts bin (the View menu brings it back)" aria-label="Hide the Parts bin">${icons.close}</button></div>
        <div class="dock-body" id="palette"></div>
      </section>
      <div class="panel-grip" id="panel-grip" title="Drag to share the height (double-click: normal)"></div>
      <section class="dock-panel inspector-panel">
        <div class="dock-title">Inspector<button class="dock-close" id="btn-inspector-close" title="Hide the Inspector (the View menu brings it back)" aria-label="Hide the Inspector">${icons.close}</button></div>
        <div class="dock-body inspector" id="inspector"></div>
      </section>
    </aside>
    <div class="bottombar">
      <div class="tb-group circuit-tools">
        ${tb("tb-rot-left", icons.rotateLeft, "Rotate left", "Turn 90° anticlockwise ( [ or Ctrl+Shift+R )")}
        ${tb("tb-rot-right", icons.rotate, "Rotate right", "Turn 90° clockwise ( ] or Ctrl+R )")}
        ${tb("tb-flip-h", icons.flipH, "Flip H", "Mirror left to right (Shift+\\)")}
        ${tb("tb-flip-v", icons.flipV, "Flip V", "Mirror top to bottom")}
        ${tb("tb-label", icons.tag, "Label", "Write a label beside the selected part (F2)")}
        ${tb("tb-delete", icons.trash, "Delete", "Delete what is selected (Del)")}
        <div class="tb-sep"></div>
      </div>
      <button class="sim-toggle" id="btn-sim" title="Start the simulation (F5)">${icons.simulate}<span>Simulate</span></button>
      <div class="routing" id="routing"></div>
      <span class="spacer"></span>
      <div class="tb-group circuit-tools">
        ${tb("tb-zoom-out", icons.zoomOut, "Zoom out", "Zoom out (Ctrl+-)")}
        <span class="zoom-text" id="zoom-text">100%</span>
        ${tb("tb-zoom-in", icons.zoomIn, "Zoom in", "Zoom in (Ctrl++)")}
        ${tb("tb-fit", icons.fit, "Fit", "Show the whole circuit (Ctrl+0)")}
        ${tb("tb-actual", icons.actual, "Real size", "Real size on the screen (Ctrl+Shift+0)")}
      </div>
    </div>
    <footer class="statusbar">
      <span id="status-text" role="status">Starting…</span>
      <span id="status-hover"></span>
      <button class="status-btn" id="btn-serial-open" title="Show the Serial Monitor (Ctrl+Shift+M)">${icons.serial}<span id="serial-open-label">Serial Monitor</span></button>
      <span id="status-xy" class="status-xy"></span>
      <span id="status-version"></span>
    </footer>`;
  // A click on a toolbar button leaves the keyboard with the circuit or the
  // code, so the next key press does not press the button again.
  for (const bar of document.querySelectorAll(".bottombar, .tabbar")) {
    bar.addEventListener("mousedown", (e) => {
      if ((e.target as Element).closest("button")) e.preventDefault();
    });
  }
}

/** The message at the left of the status bar: what the student is doing, a
 *  likely mistake ("warn") or something that did not work ("error"). */
export function setStatus(text: string, kind: "" | "warn" | "error" = ""): void {
  const s = $("#status-text");
  s.textContent = text;
  s.title = text;
  s.className = kind;
}

/** Lets the student drag an edge. `move` gets the pointer place; a
 *  double-click calls `reset`. */
export function dragEdge(grip: HTMLElement, move: (e: PointerEvent) => void, reset: () => void): void {
  grip.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    grip.setPointerCapture(e.pointerId);
    grip.classList.add("dragging");
    const up = (): void => {
      grip.classList.remove("dragging");
      grip.removeEventListener("pointermove", move);
      grip.removeEventListener("pointerup", up);
      grip.removeEventListener("pointercancel", up);
    };
    grip.addEventListener("pointermove", move);
    grip.addEventListener("pointerup", up);
    grip.addEventListener("pointercancel", up);
  });
  grip.addEventListener("dblclick", reset);
}

/** A size kept on this computer (the height of a pane, for example). */
export const saved = {
  get(name: string): number | null {
    try {
      const v = Number(localStorage.getItem(name));
      return Number.isFinite(v) && v > 0 ? v : null;
    } catch {
      return null;
    }
  },
  set(name: string, value: number): void {
    try {
      localStorage.setItem(name, String(Math.round(value * 100) / 100));
    } catch {
      // Not kept; the size still applies now.
    }
  },
};
