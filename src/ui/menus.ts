// What stands in the menu bar and in the right-click menus of the workspace.
import type { App } from "../app";
import { runsCode } from "../code";
import type { PlacedPart, Wire } from "../api";
import { BREADBOARDS } from "../prefs";
import { showAbout } from "./about";
import { showFirmware } from "./firmware";
import { showHelp } from "./help";
import { buildMenuBar, showContextMenu, type MenuItem } from "./menu";
import { LEGS } from "./legs";
import { $, setStatus } from "./shell";
import { showShortcuts } from "./shortcuts";
import { TAG_COLORS, TAG_SIZES, hasTag, tagColor, tagSize } from "./tags";
import { WIRE_COLORS } from "./wires";

const showError = (msg: string): void => setStatus(msg, "error");

/** Fills the menu bar. Returns the right-click menu of the workspace. */
export function buildMenus(app: App): (x: number, y: number, onTag: boolean) => void {
  const { actions, codeView, editor, files, layout, prefs, serial, sim, workspace } = app;

  const parts = (): PlacedPart[] => editor.selectedParts();
  const wires = (): Wire[] => editor.selectedWires();
  const wireIds = (): string[] => wires().map((w) => w.id);
  const hasPart = (): boolean => parts().length > 0;
  const hasWire = (): boolean => wires().length > 0;
  const hasAny = (): boolean => editor.selected.length > 0;
  /** Everything selected that can be locked is locked. */
  const locked = (): boolean => {
    const list = editor.selected.filter((i) => i.type !== "wire");
    return list.length > 0 && list.every((i) => editor.isLocked(i));
  };
  const canTurn = (): boolean => parts().some((p) => p.props.locked !== "1");

  const colorItems = (): MenuItem[] =>
    WIRE_COLORS.map(([n, c]) => ({
      label: n,
      color: c,
      checked: () => (hasWire() ? wires().every((w) => w.color === c) : workspace.wireColor === c),
      action: () => actions.wireColor(c),
    }));
  const turnItems = (): MenuItem[] => [
    { label: "90° clockwise", shortcut: "]", action: () => actions.rotate(90) },
    { label: "90° anticlockwise", shortcut: "[", action: () => actions.rotate(-90) },
    { label: "180°", action: () => actions.rotate(180) },
    { label: "45° clockwise", shortcut: "Ctrl+Alt+R", action: () => actions.rotate(45) },
    { label: "45° anticlockwise", action: () => actions.rotate(-45) },
    { label: "Set angle…", enabled: () => parts().length === 1, action: () => void actions.setAngle() },
  ];
  const lockItem = (): MenuItem => ({
    label: locked() ? "Unlock" : "Lock in place",
    enabled: () => editor.selected.some((i) => i.type !== "wire"),
    action: () => actions.lock(!locked()),
  });
  const labelled = (): PlacedPart[] => parts().filter(hasTag);
  /** What can be done with the labels of the selected parts. */
  const tagItems = (): MenuItem[] => [
    { label: "Write in it…", shortcut: "F2", enabled: () => parts().length === 1, action: () => actions.label() },
    {
      label: "Colour",
      submenu: () => TAG_COLORS.map(([id, n, fill]): MenuItem => ({ label: n, color: fill, checked: () => labelled().every((p) => tagColor(p)[0] === id), action: () => actions.styleLabel({ tagColor: id }) })),
    },
    {
      label: "Size",
      submenu: () => TAG_SIZES.map(([id, n, size]): MenuItem => ({ label: n, checked: () => labelled().every((p) => tagSize(p) === size), action: () => actions.styleLabel({ tagSize: id }) })),
    },
    { label: "Put it beside the part again", enabled: () => labelled().length === 1, action: () => workspace.resetTag(labelled()[0]?.id ?? "") },
    "-",
    { label: "Remove", action: () => actions.unlabel(parts()) },
  ];
  const labelItem = (): MenuItem =>
    labelled().length
      ? { label: labelled().length > 1 ? "Labels" : "Label", submenu: tagItems }
      : { label: parts().length > 1 ? "Add labels" : "Add a label…", shortcut: "F2", enabled: hasPart, action: () => actions.label() };
  const labelAllItem = (): MenuItem => ({ label: "Label every part", enabled: () => editor.project.parts.some((p) => !hasTag(p)), action: () => actions.labelAll() });
  const clipItems = (): MenuItem[] => [
    { label: "Cut", shortcut: "Ctrl+X", enabled: hasAny, action: () => workspace.cut() },
    { label: "Copy", shortcut: "Ctrl+C", enabled: hasAny, action: () => workspace.copy() },
    { label: "Paste", shortcut: "Ctrl+V", enabled: () => workspace.canPaste, action: () => workspace.paste() },
    { label: "Duplicate", shortcut: "Ctrl+D", enabled: hasAny, action: () => actions.duplicate() },
    { label: "Delete", shortcut: "Del", enabled: hasAny, action: () => actions.remove() },
  ];

  const legItems = (p: PlacedPart): MenuItem[] => {
    const free = (): boolean => p.props.locked !== "1";
    return [
      { label: "Longer", enabled: free, action: () => workspace.stretchLegs(p.id, true) },
      { label: "Shorter", enabled: free, action: () => workspace.stretchLegs(p.id, false) },
      { label: "Normal", enabled: () => free() && p.legs !== undefined, action: () => editor.resetLegs(p.id) },
    ];
  };

  const partItems = (): MenuItem[] => {
    const one = parts().length === 1 && editor.selected.length === 1 ? parts()[0] : undefined;
    const code = one && runsCode(one.kind) ? one : undefined;
    const top: MenuItem[] = [];
    if (code) top.push({ label: "Write its code…", shortcut: "Double-click", action: () => actions.editCode(code.id) });
    if (one?.kind === "dc-supply") top.push({ label: "Set voltage and current…", shortcut: "Double-click", action: () => void actions.supply(one.id) });
    if (top.length) top.push("-");
    return [
      ...top,
      labelItem(),
      "-",
      { label: "Rotate", enabled: canTurn, submenu: turnItems },
      { label: "Flip horizontal", shortcut: "Shift+\\", enabled: canTurn, action: () => actions.flip("h") },
      { label: "Flip vertical", enabled: canTurn, action: () => actions.flip("v") },
      ...(one && LEGS[one.kind] ? [{ label: "Legs", submenu: () => legItems(one) } as MenuItem] : []),
      "-",
      { label: "Bring to front", enabled: hasPart, action: () => editor.reorderSelected(true) },
      { label: "Send to back", enabled: hasPart, action: () => editor.reorderSelected(false) },
      lockItem(),
      "-",
      ...clipItems(),
    ];
  };

  const wireItems = (): MenuItem[] => [
    { label: "Wire colour", submenu: colorItems },
    "-",
    { label: "Straight", enabled: hasWire, checked: () => hasWire() && wires().every((w) => !w.curved), action: () => editor.setWireCurved(wireIds(), false) },
    { label: "Curved", enabled: hasWire, checked: () => hasWire() && wires().every((w) => w.curved), action: () => editor.setWireCurved(wireIds(), true) },
    {
      label: "Remove all bends",
      enabled: () => wires().length === 1 && (wires()[0]?.points.length ?? 0) > 0,
      action: () => editor.setWirePoints(wireIds()[0] ?? "", []),
    },
    "-",
    {
      label: "New wires are curved",
      checked: () => prefs.value.curvyWires,
      action: () => {
        prefs.update({ curvyWires: !prefs.value.curvyWires });
        setStatus(prefs.value.curvyWires ? "New wires will be curved." : "New wires will be straight.");
      },
    },
    {
      label: "Red from +, black from −",
      checked: () => prefs.value.autoWireColors,
      action: () => {
        prefs.update({ autoWireColors: !prefs.value.autoWireColors });
        setStatus(prefs.value.autoWireColors ? "A wire from + will be red and a wire from − black." : "Every new wire will have the chosen colour.");
      },
    },
    "-",
    ...clipItems(),
  ];

  /** The breadboard that the size menu works on: the selected one, or the only one. */
  const board = (): string | null => {
    const sel = editor.selection;
    if (sel?.type === "breadboard") return sel.id;
    return editor.project.breadboards.length === 1 ? (editor.project.breadboards[0]?.id ?? null) : null;
  };
  const sizeItems = (): MenuItem[] =>
    BREADBOARDS.filter(([k]) => k !== "none").map(
      ([k, n]): MenuItem => ({
        label: n,
        checked: () => editor.breadboard(board() ?? "")?.kind === k,
        enabled: () => !files.closed && (board() !== null || editor.project.breadboards.length === 0),
        action: () => {
          const id = board();
          if (id) editor.setBreadboardKind(id, k);
          else editor.setBreadboard(k);
        },
      }),
    );
  const boardItems = (): MenuItem[] => [{ label: "Size", submenu: sizeItems }, lockItem(), "-", ...clipItems()];

  const severalItems = (): MenuItem[] => [
    ...(hasPart() ? ([labelItem(), "-"] as MenuItem[]) : []),
    { label: "Rotate", enabled: canTurn, submenu: () => turnItems().slice(0, 5) },
    { label: "Flip horizontal", shortcut: "Shift+\\", enabled: canTurn, action: () => actions.flip("h") },
    { label: "Flip vertical", enabled: canTurn, action: () => actions.flip("v") },
    { label: "Wire colour", enabled: hasWire, submenu: colorItems },
    lockItem(),
    "-",
    ...clipItems(),
  ];

  const zoomItems = (): MenuItem[] => [
    { label: "Zoom in", shortcut: "Ctrl++", action: () => workspace.zoomBy(1.25) },
    { label: "Zoom out", shortcut: "Ctrl+-", action: () => workspace.zoomBy(0.8) },
    { label: "Whole circuit", shortcut: "Ctrl+0", action: () => workspace.fit() },
    { label: "Real size", shortcut: "Ctrl+Shift+0", action: () => workspace.actualSize() },
  ];
  const gridItems = (): MenuItem[] => [
    { label: "Show grid", checked: () => prefs.value.showGrid, action: () => prefs.update({ showGrid: !prefs.value.showGrid }) },
    { label: "Align to grid", checked: () => prefs.value.alignToGrid, action: () => actions.setAlign(!prefs.value.alignToGrid) },
  ];
  const emptyItems = (): MenuItem[] => [
    { label: "Paste", shortcut: "Ctrl+V", enabled: () => workspace.canPaste, action: () => workspace.paste() },
    { label: "Select all", shortcut: "Ctrl+A", enabled: () => !files.closed, action: () => actions.selectAll() },
    "-",
    ...zoomItems(),
    "-",
    ...gridItems(),
    { label: "Colour of new wires", submenu: colorItems },
    labelAllItem(),
  ];

  const viewItems = (): MenuItem[] => [
    { label: "Breadboard", shortcut: "Ctrl+1", checked: () => layout.view === "circuit", action: () => layout.show("circuit") },
    { label: "Code", shortcut: "Ctrl+2", checked: () => layout.view === "code", action: () => layout.show("code") },
    { label: "Side by side", shortcut: "Ctrl+3", checked: () => layout.view === "split", action: () => layout.show("split") },
    "-",
    ...zoomItems(),
    "-",
    ...gridItems().slice(0, 1),
    { label: "Breadboard size", submenu: sizeItems },
    "-",
    { label: serial.name, shortcut: "Ctrl+Shift+M", checked: () => serial.shown, action: () => serial.toggle() },
    { label: "Parts bin", checked: () => layout.dockShown("parts"), action: () => actions.toggleDock("parts") },
    { label: "Inspector", checked: () => layout.dockShown("inspector"), action: () => actions.toggleDock("inspector") },
    "-",
    { label: "Presentation mode", shortcut: "F11", checked: () => layout.presenting, action: () => void actions.present() },
  ];

  const exampleItems = (): MenuItem[] => [
    { label: "All examples…", shortcut: "Ctrl+Shift+O", action: () => files.browseExamples() },
    "-",
    ...files.examples.map(
      (b): MenuItem => ({
        label: b.name,
        submenu: () => b.items.map((i): MenuItem => ({ label: i.title, action: () => void files.openExample(b.id, i.id) })),
      }),
    ),
  ];
  const folderOf = (path: string): string => path.split(/[\\/]/).slice(-2, -1)[0] ?? "";
  const recentItems = (): MenuItem[] => [
    ...files.recent.map((r, i): MenuItem => ({ label: `${i + 1}  ${r.name}`, shortcut: folderOf(r.path), action: () => void files.open(r.path) })),
    "-",
    { label: "Clear recent list", action: () => files.clearRecent() },
  ];

  buildMenuBar($("#menubar"), [
    {
      label: "File",
      items: () => [
        { label: "New", shortcut: "Ctrl+N", action: () => void files.fresh() },
        { label: "Open…", shortcut: "Ctrl+O", action: () => void files.open() },
        { label: "Recent", enabled: () => files.recent.length > 0, submenu: recentItems },
        { label: "Examples", enabled: () => files.examples.length > 0, submenu: exampleItems },
        { label: "Close", shortcut: "Ctrl+W", enabled: () => !files.closed, action: () => void files.fresh(true) },
        "-",
        { label: "Save", shortcut: "Ctrl+S", enabled: () => !files.closed, action: () => void files.save(false) },
        { label: "Save as…", shortcut: "Ctrl+Shift+S", enabled: () => !files.closed, action: () => void files.save(true) },
        "-",
        { label: "Export as picture (PNG/JPG)…", shortcut: "Ctrl+E", action: () => void files.exportPicture() },
        {
          label: "ESP8266 MicroPython firmware…",
          action: () =>
            void showFirmware(false, (text, warn) => setStatus(text, warn ? "error" : "")).then((ok) => {
              if (ok) sim.firmwareAdded();
            }),
        },
        "-",
        { label: "Preferences…", shortcut: "Ctrl+,", action: () => void actions.preferences() },
        "-",
        { label: "Exit", shortcut: "Alt+F4", action: () => files.exit() },
      ],
    },
    {
      label: "Edit",
      items: () => {
        const code = actions.inCode;
        return [
          { label: "Undo", shortcut: "Ctrl+Z", enabled: () => (code ? codeView.canUndo : editor.canUndo), action: () => actions.undo() },
          { label: "Redo", shortcut: "Ctrl+Y", enabled: () => (code ? codeView.canRedo : editor.canRedo), action: () => actions.redo() },
          "-",
          { label: "Cut", shortcut: "Ctrl+X", enabled: () => (code ? codeView.hasSelection : hasAny()), action: () => actions.cut() },
          { label: "Copy", shortcut: "Ctrl+C", enabled: () => (code ? codeView.hasSelection : hasAny()), action: () => actions.copy() },
          { label: "Paste", shortcut: "Ctrl+V", enabled: () => code || workspace.canPaste, action: () => actions.paste() },
          ...(code
            ? ([
                "-",
                { label: "Select all", shortcut: "Ctrl+A", action: () => actions.selectAll() },
                { label: "Find and replace…", shortcut: "Ctrl+F", action: () => actions.find() },
                { label: "Comment / uncomment lines", shortcut: "Ctrl+/", action: () => codeView.comment() },
                { label: "Tidy the code", shortcut: "Ctrl+T", enabled: () => codeView.canTidy, action: () => codeView.tidy() },
              ] as MenuItem[])
            : ([
                { label: "Paste in the same place", shortcut: "Ctrl+Shift+V", enabled: () => workspace.canPaste, action: () => actions.paste(true) },
                { label: "Duplicate", shortcut: "Ctrl+D", enabled: hasAny, action: () => actions.duplicate() },
                { label: "Delete", shortcut: "Del", enabled: hasAny, action: () => actions.remove() },
                "-",
                { label: "Select all", shortcut: "Ctrl+A", enabled: () => !files.closed, action: () => actions.selectAll() },
                { label: "Select none", shortcut: "Esc", enabled: hasAny, action: () => editor.select(null) },
                { label: "Find a part…", shortcut: "Ctrl+F", action: () => actions.find() },
                "-",
                ...gridItems().slice(1),
              ] as MenuItem[])),
        ];
      },
    },
    {
      label: "Part",
      items: () => [
        ...partItems(),
        "-",
        labelAllItem(),
        { label: "Remove every label", enabled: () => editor.project.parts.some(hasTag), action: () => actions.unlabel(editor.project.parts) },
      ],
    },
    { label: "Wire", items: wireItems },
    { label: "View", items: viewItems },
    {
      label: "Simulate",
      items: () => [
        {
          label: sim.running ? "Stop the simulation" : "Start the simulation",
          shortcut: "F5",
          enabled: () => sim.running || sim.blocker() === null,
          action: () => sim.toggle(),
        },
        { label: "Start again", enabled: () => sim.running, action: () => sim.start() },
        "-",
        { label: "Check the code for mistakes", enabled: () => !sim.building, action: () => void sim.check() },
        "-",
        { label: "Buzzer sound", checked: () => prefs.value.buzzerSound, action: () => prefs.update({ buzzerSound: !prefs.value.buzzerSound }) },
      ],
    },
    {
      label: "Help",
      items: () => [
        { label: "User Guide", shortcut: "F1", action: () => showHelp(showError) },
        { label: "Keyboard and mouse…", action: showShortcuts },
        { label: "Examples…", action: () => files.browseExamples() },
        "-",
        { label: "About VSA Simulator", action: () => void showAbout(showError) },
      ],
    },
  ]);

  return (x, y, onTag) => {
    const list = editor.selected;
    const type = onTag ? "tag" : list.length === 1 ? list[0]?.type : list.length ? "several" : null;
    const items = type === "tag" ? tagItems() : type === "part" ? partItems() : type === "wire" ? wireItems() : type === "breadboard" ? boardItems() : type === "several" ? severalItems() : emptyItems();
    showContextMenu(items, x, y);
  };
}
