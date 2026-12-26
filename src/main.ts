import "./styles.css";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { errorText, getAppInfo, getBreadboardLayout, getCatalogue, type BreadboardKind, type BreadboardLayout, type PartDef } from "./api";
import { Actions } from "./actions";
import type { App } from "./app";
import { effectiveCode, langOf, runsCode } from "./code";
import { Editor, joints } from "./editor";
import { Files } from "./files";
import { BREADBOARDS, Preferences } from "./prefs";
import { Simulation } from "./simulation";
import { CodeView } from "./ui/codeview";
import { ControlPopup } from "./ui/control";
import { installDefs } from "./ui/defs";
import { showHelp } from "./ui/help";
import { icons } from "./ui/icons";
import { Inspector } from "./ui/inspector";
import { Layout } from "./ui/layout";
import { buildMenus } from "./ui/menus";
import { PartsBin, type BinItem } from "./ui/palette";
import { SerialMonitor } from "./ui/serial";
import { $, buildShell, setStatus } from "./ui/shell";
import { installKeys } from "./ui/shortcuts";
import { Workspace } from "./ui/workspace";

const START_NOTE = `
  <button class="icon-btn small-btn" data-act="close" title="Close (File > Preferences brings it back)" aria-label="Close">${icons.close}</button>
  <b>Start here</b>
  <ol>
    <li>Drag parts from the <b>Parts</b> bin.</li>
    <li>Drag from hole to hole for a wire.</li>
    <li>Press <b>Simulate</b>.</li>
  </ol>
  <button class="btn small" data-act="examples">Open an example…</button> <button class="btn small" data-act="help">User Guide</button>`;

const plural = (n: number, word: string): string => `${n} ${word}${n === 1 ? "" : "s"}`;
const showError = (e: unknown): void => setStatus(errorText(e), "error");

/** The parts and the breadboard sizes, fetched once from Rust. */
async function loadCatalogue(): Promise<{ parts: PartDef[]; layouts: Map<BreadboardKind, BreadboardLayout> }> {
  const layouts = new Map<BreadboardKind, BreadboardLayout>();
  try {
    const parts = await getCatalogue();
    for (const [k] of BREADBOARDS) if (k !== "none") layouts.set(k, await getBreadboardLayout(k));
    return { parts, layouts };
  } catch (e) {
    showError(e);
    return { parts: [], layouts };
  }
}

async function main(): Promise<void> {
  installDefs();
  buildShell();
  const win = getCurrentWindow();
  const { parts, layouts } = await loadCatalogue();
  const editor = new Editor(new Map(parts.map((p) => [p.kind, p])), showError);

  // ---- The parts of the window. Their events come after everything exists ----

  const workspace: Workspace = new Workspace($("#workspace"), editor, {
    onHover: (text) => {
      $("#status-hover").textContent = text;
    },
    onZoom: (percent) => {
      $("#zoom-text").textContent = `${percent}%`;
    },
    onStatus: (text, warn) => setStatus(text || "Ready.", warn ? "warn" : ""),
    onPointer: (x, y) => {
      $("#status-xy").textContent = `x: ${x.toFixed(2)}  y: ${y.toFixed(2)} in`;
    },
    onContextMenu: (x, y, onTag) => contextMenu(x, y, onTag),
    onPress: (id, down) => sim.press(id, down),
    onControl: (id, at) => controls.open(id, at),
    onPartDialog: (id) => void actions.supply(id),
    onOpenCode: (id) => actions.editCode(id),
  });
  const controls = new ControlPopup($("#workspace"), editor);
  const addItem = (item: BinItem): void => {
    if (files.closed) return;
    if (item.type === "part") workspace.addPart(item.def.kind, item.props);
    else workspace.addBreadboard(item.layout.kind, item.layout);
  };
  const inspector: Inspector = new Inspector($("#inspector"), editor, {
    turn: (id, degrees) => actions.turnTo(id, degrees),
    sim: () => workspace.sim,
    setWireColor: (c) => actions.wireColor(c),
    breadboards: BREADBOARDS,
    add: addItem,
    editCode: (id) => actions.editCode(id),
    stretchLegs: (id, longer) => workspace.stretchLegs(id, longer),
    editTag: () => actions.label(),
    pointAt: (e) => workspace.pointAt(e),
  });
  const bin = new PartsBin(
    $("#palette"),
    parts,
    BREADBOARDS.flatMap(([k, title]) => {
      const layout = layouts.get(k);
      return layout ? [{ type: "breadboard" as const, name: title.replace(/ \(.*$/, ""), title, layout }] : [];
    }),
    {
      choose: (item) => {
        editor.select(null);
        inspector.peek(item);
        setStatus(`${item.name}: drag it onto the workspace, or double-click it.`);
      },
      drag: (item, e) => {
        if (files.closed) return;
        if (item.type === "part") workspace.beginPlace(item.def.kind, e, item.props);
        else workspace.beginPlaceBreadboard(item.layout.kind, item.layout, e);
      },
      add: addItem,
    },
  );
  const codeView: CodeView = new CodeView($("#code-view"), editor, {
    setStatus: (msg, warn) => setStatus(msg, warn ? "warn" : ""),
    simulate: () => sim.toggle(),
    restart: () => sim.start(),
    check: () => void sim.check(),
    label: (p) => editor.label(p),
  });
  const serial: SerialMonitor = new SerialMonitor($("#serial"), {
    setStatus,
    send: (board, text) => sim.send(board, text),
    onShown: () => undefined,
  });
  const layout = new Layout({
    onView: (view) => {
      if (view === "circuit") return;
      codeView.render();
      if (view === "code") requestAnimationFrame(() => codeView.focus());
    },
    setFullscreen: (on) => win.setFullscreen(on).catch(() => undefined),
    serialShown: () => serial.shown,
    showSerial: (on) => serial.show(on),
  });
  const prefs = new Preferences((p) => {
    workspace.alignToGrid = p.alignToGrid;
    workspace.curvyWires = p.curvyWires;
    workspace.autoWireColors = p.autoWireColors;
    document.body.classList.toggle("no-grid", !p.showGrid);
    document.body.classList.toggle("no-start-card", !p.startCard);
  });
  const sim: Simulation = new Simulation({
    editor,
    workspace,
    layout,
    serial,
    codeView,
    inspector,
    controls,
    closed: () => files.closed,
    soundOn: () => prefs.value.buzzerSound,
  });
  const base = { editor, workspace, layout, bin, codeView, serial, sim, prefs };
  const files: Files = new Files(base);
  const actions: Actions = new Actions({ ...base, files });
  const app: App = { ...base, files, actions };
  const contextMenu = buildMenus(app);
  installKeys(app, controls);

  // ---- Keeping everything up to date ----

  let title = "";
  /** The project name in the tab bar and window title, with • when not saved. */
  const updateTitle = (): void => {
    const name = `${editor.name}${editor.dirty ? " •" : ""}`;
    $("#project-name").title = editor.path ?? "This project is not saved yet.";
    if (name === title) return;
    title = name;
    $("#project-name").textContent = name;
    win.setTitle(`${name} - VSA Simulator`).catch(() => undefined);
  };
  editor.onCodeChange = () => {
    updateTitle();
    sim.codeChanged();
  };
  editor.onLoad = () => codeView.reset();

  let boards = "";
  let circuit = "";
  let warning = "";
  editor.subscribe(() => {
    const { parts: ps, wires, breadboards } = editor.project;
    const shown = JSON.stringify(breadboards);
    if (shown !== boards) {
      boards = shown;
      workspace.setBreadboards(
        breadboards.flatMap((placement) => {
          const l = layouts.get(placement.kind);
          return l ? [{ placement, layout: l }] : [];
        }),
      );
    }
    workspace.render();
    if (editor.selected.length) bin.clear();
    inspector.update();
    controls.sync();
    if (layout.codeShown) codeView.render();
    serial.setBoards(
      ps.filter((p) => runsCode(p.kind)).map((p) => ({ id: p.id, label: editor.label(p), python: langOf(p) === "python" && effectiveCode(p) !== null })),
    );
    const turns = editor.selectedParts().some((p) => p.props.locked !== "1");
    for (const id of ["#tb-rot-left", "#tb-rot-right", "#tb-flip-h", "#tb-flip-v"]) $<HTMLButtonElement>(id).disabled = !turns;
    $<HTMLButtonElement>("#tb-label").disabled = !editor.selectedParts().length;
    $<HTMLButtonElement>("#tb-delete").disabled = !editor.selected.length;
    $("#routing").textContent = `${plural(ps.length, "part")} · ${plural(wires.length, "wire")} · ${plural(joints(editor.connections), "connection")}`;
    $("#start-note").hidden = files.closed || ps.length > 0 || wires.length > 0;
    updateTitle();
    sim.showButton();
    // A running simulation is told only about changes of the circuit.
    const now = sim.running ? JSON.stringify([breadboards, ps.map((p) => ({ ...p, props: { ...p.props, label: "", locked: "" } })), wires]) : "";
    if (now !== circuit) {
      const first = circuit === "";
      circuit = now;
      if (now && !first) sim.circuitChanged();
    }
    // Mistakes that are wrong at once; the others are shown when it runs.
    const says = editor.connections?.warnings[0] ?? editor.connections?.hints.find((h) => h.early)?.text ?? "";
    if (says !== warning) {
      warning = says;
      if (says && !sim.running) setStatus(says, "warn");
    }
  });

  $("#start-note").innerHTML = START_NOTE;
  $("#start-note").addEventListener("click", (e) => {
    const act = (e.target as Element).closest<HTMLElement>("button")?.dataset.act;
    if (act === "close") {
      prefs.update({ startCard: false });
      setStatus("The Start here card is closed. File > Preferences brings it back.");
    }
    if (act === "examples") files.browseExamples();
    if (act === "help") showHelp(showError);
  });

  // The programs wait while nobody is looking.
  const pause = async (): Promise<void> => sim.pause(document.hidden || (await win.isMinimized().catch(() => false)));
  document.addEventListener("visibilitychange", () => void pause());
  void win.onResized(() => void pause());
  void win.onCloseRequested(async (event) => {
    if (!editor.dirty) return;
    event.preventDefault();
    if (await files.confirmLeave()) await win.destroy();
  });

  // ---- Start ----

  getAppInfo()
    .then((info) => ($("#status-version").textContent = `${info.organisation} | v${info.version}`))
    .catch(showError);
  await prefs.load();
  editor.load(files.blank(), null, "Untitled");
  workspace.fit();
  setStatus("Ready. Drag parts from the Parts bin onto the breadboard, then press Simulate.");
  await files.openStartup();
}

main().catch((e: unknown) => {
  // Show start-up problems instead of an empty window.
  const msg = e instanceof Error ? `${e.message}\n${e.stack ?? ""}` : String(e);
  document.body.insertAdjacentHTML("beforeend", `<pre class="fatal"></pre>`);
  const pre = document.querySelector(".fatal");
  if (pre) pre.textContent = `VSA Simulator could not start:\n${msg}`;
});
