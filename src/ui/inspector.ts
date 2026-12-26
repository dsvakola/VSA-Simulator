// The Inspector, under the Parts bin: what the selected part, wire or
// breadboard is, its settings and its connections, and its voltage and current
// while simulating. It also shows what a part in the Parts bin is.
import type { BreadboardKind, Endpoint, PartDef, PartState, PlacedPart, SimResult, Wire } from "../api";
import { LANG_NAMES, effectiveCode, langOf, runsCode } from "../code";
import type { Editor } from "../editor";
import { icons } from "./icons";
import { morph } from "./morph";
import { pinTitle } from "./names";
import { breadboardIcon, type BinItem } from "./palette";
import { BREADBOARD_ABOUT, PART_INFO } from "./partinfo";
import { LEGS } from "./legs";
import { LED_COLORS, ohmsText } from "./parts";
import { TAG_COLORS, TAG_SIZES, hasTag, tagColor, tagSize } from "./tags";
import { partPicture, binPicture } from "./views";
import { WIRE_COLORS } from "./wires";

export interface InspectorDeps {
  /** Turns a part to an angle. */
  turn: (id: string, degrees: number) => void;
  sim: () => SimResult | null;
  setWireColor: (color: string) => void;
  breadboards: Array<[BreadboardKind, string]>;
  /** Puts something from the Parts bin on the workspace. */
  add: (item: BinItem) => void;
  editCode: (id: string) => void;
  /** Makes the legs of a part longer or shorter by one hole. */
  stretchLegs: (id: string, longer: boolean) => void;
  /** Lets the student write the label of a part. */
  editTag: (id: string) => void;
  /** Lights up a pin on the workspace with what is connected to it. */
  pointAt: (e: Endpoint | null) => void;
}

const esc = (s: string): string => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/** Standard resistor values offered in the list (any value can be typed). */
const E12 = ["10", "22", "47", "100", "150", "220", "330", "470", "680", "1000", "2200", "3300", "4700", "10000", "22000", "47000", "100000", "1000000"];

/** Reads "4.7k", "220", "1M", "10 kΩ" into ohms. */
export function parseOhms(text: string): number | null {
  const m = /^\s*([\d.]+)\s*([kKmM]?)\s*(?:Ω|ohms?)?\s*$/.exec(text);
  if (!m) return null;
  const n = Number(m[1]);
  if (!Number.isFinite(n) || n <= 0) return null;
  const mult = m[2] === "k" || m[2] === "K" ? 1e3 : m[2] === "M" || m[2] === "m" ? 1e6 : 1;
  return n * mult;
}

const amps = (a: number): string => {
  const x = Math.abs(a);
  if (x >= 1) return `${a.toFixed(2)} A`;
  if (x >= 1e-3) return `${(a * 1e3).toFixed(1)} mA`;
  if (x >= 1e-6) return `${(a * 1e6).toFixed(0)} µA`;
  return "0 mA";
};
const volts = (v: number): string => `${v.toFixed(2)} V`;
const shortPin = (pin: string): string => pin.replace(/\.\d+$/, "").replace(/^-$/, "−");

const row = (label: string, control: string): string => `<div class="ins-row"><label>${label}</label><div class="ins-ctl">${control}</div></div>`;
const section = (title: string, body: string): string => (body ? `<section class="ins-sec"><h4>${title}</h4>${body}</section>` : "");
const select = (prop: string, options: Array<[string, string]>, value: string): string =>
  `<select data-prop="${prop}">${options.map(([v, t]) => `<option value="${esc(v)}"${v === value ? " selected" : ""}>${esc(t)}</option>`).join("")}</select>`;
const slider = (prop: string, value: string, left: string, right: string, min = 0, max = 100): string =>
  `<div class="ins-slider"><span>${left}</span><input type="range" min="${min}" max="${max}" step="1" data-prop="${prop}" value="${esc(value)}"/><span>${right}</span></div>`;
const button = (act: string, text: string, title = ""): string => `<button class="mini-btn" data-act="${act}"${title ? ` title="${title}"` : ""}>${text}</button>`;
/** A row of coloured buttons: id, name and colour of each. */
const colorRow = (attr: string, list: Array<[string, string, string]>, value: string | null): string =>
  row("Colour", `<div class="ins-swatches">${list.map(([id, n, c]) => `<button class="swatch${id === value ? " active" : ""}" data-${attr}="${id}" title="${n}" aria-label="${n}" style="--c:${c}"></button>`).join("")}</div>`);
const swatches = (color: string | null): string => colorRow("color", WIRE_COLORS.map(([n, c]) => [c, n, c]), color);
const tips = (list: string[]): string => `<section class="ins-sec tips"><h4>Tips</h4><ul>${list.map((t) => `<li>${t}</li>`).join("")}</ul></section>`;

/** The program row: the language of the board's code, written in the Code tab. */
const programText = (p: PlacedPart): string =>
  `${effectiveCode(p) === null ? "from an older version (no code)" : LANG_NAMES[langOf(p)]} ${button("code", "Open the code")}`;

export class Inspector {
  private lastKey = "";
  /** The part of the Parts bin that is shown while nothing is selected. */
  private bin: BinItem | null = null;
  /** A slider is being dragged: the change is one undo step. */
  private sliding = false;
  private readonly body = document.createElement("div");
  private readonly live = document.createElement("div");

  constructor(
    host: HTMLElement,
    private readonly editor: Editor,
    private readonly deps: InspectorDeps,
  ) {
    host.append(this.body, this.live);
    host.addEventListener("change", (e) => this.onChange(e.target as HTMLElement));
    host.addEventListener("input", (e) => this.onInput(e.target as HTMLElement));
    host.addEventListener("click", (e) => this.onClick(e.target as HTMLElement));
    host.addEventListener("keydown", (e) => {
      const t = e.target;
      if (!(t instanceof HTMLInputElement)) return;
      // Esc leaves a box unchanged, Enter takes its value; the keys then work the circuit again.
      if (e.key === "Escape") {
        t.value = t.getAttribute("value") ?? "";
        t.blur();
        e.preventDefault();
      } else if (e.key === "Enter") t.blur();
    });
    host.addEventListener("pointerover", (e) => {
      const pin = (e.target as Element).closest<HTMLElement>(".ins-pin")?.dataset.pin;
      const part = this.part;
      this.deps.pointAt(pin && part ? { type: "pin", part: part.id, pin } : null);
    });
    host.addEventListener("pointerleave", () => this.deps.pointAt(null));
  }

  private get part(): PlacedPart | undefined {
    const sel = this.editor.selection;
    return sel?.type === "part" ? this.editor.part(sel.id) : undefined;
  }

  /** Shows what something in the Parts bin is, until something is selected. */
  peek(item: BinItem): void {
    this.bin = item;
    this.update();
  }

  /** Shows the selection. Redraws only what changed. */
  update(): void {
    const ed = this.editor;
    const sel = ed.selection;
    if (ed.selected.length) this.bin = null;
    const part = this.part;
    const wire = sel?.type === "wire" ? ed.wire(sel.id) : undefined;
    const board = sel?.type === "breadboard" ? ed.breadboard(sel.id) : undefined;
    const key = JSON.stringify([ed.selected, part, wire, board, this.bin?.name, ed.project.breadboards.length, ed.project.parts.length, ed.project.wires.length, ed.connections]);
    if (key !== this.lastKey) {
      this.lastKey = key;
      morph(
        this.body,
        part ? this.partHtml(part) : wire ? this.wireHtml(wire) : board ? this.boardHtml(board.id) : ed.selected.length ? this.severalHtml() : this.bin ? this.binHtml(this.bin) : this.emptyHtml(),
      );
    }
    this.updateLive(part);
  }

  // ---------- What is shown ----------

  private head(title: string, sub: string, lock: boolean | null = null): string {
    return `<div class="ins-head"><div class="ins-title">${title}</div><div class="ins-sub">${esc(sub)}</div>${
      lock === null ? "" : `<button class="icon-btn ins-lock${lock ? " on" : ""}" data-act="lock" title="${lock ? "Locked in place. Click to let it move." : "Lock it in place"}" aria-pressed="${lock}">${lock ? icons.lock : icons.unlock}</button>`
    }</div>`;
  }

  private emptyHtml(): string {
    const p = this.editor.project;
    return `${this.head("Nothing selected", `${p.parts.length} parts, ${p.wires.length} wires and ${p.breadboards.length} ${p.breadboards.length === 1 ? "breadboard" : "breadboards"}`)}
      ${tips([
        "Click a part to see its settings here.",
        "Drag from a hole, a pin or a leg to another one to add a wire.",
        "Drag a wire to bend it. Double-click a bend to remove it.",
        "Point at a hole: everything connected to it lights up.",
        "The end of a leg is <b class=\"good\">green</b> when it is connected and <b class=\"warn\">red</b> when it is not.",
        "Double-click a board to write its code, and any other part to write a label.",
        "Ctrl+A selects everything; then drag any of it to move it all.",
      ])}`;
  }

  private binHtml(item: BinItem): string {
    const add = `<button class="btn primary ins-add" data-act="add">Add to the circuit</button>`;
    if (item.type === "breadboard") {
      return `${this.head(esc(item.name), item.title.replace(/^.*\((.*)\)$/, "$1"))}<div class="ins-image">${breadboardIcon(item.layout)}</div>
        <p class="ins-about">${BREADBOARD_ABOUT}</p>${add}`;
    }
    const pins = item.def.pins.length <= 8 ? item.def.pins.map((q) => `<div class="ins-pin plain"><b>${esc(shortPin(q.name))}</b><span>${esc(pinTitle(item.def, q.name).replace(` (${shortPin(q.name)})`, ""))}</span></div>`).join("") : "";
    return `${this.head(esc(item.name), item.def.breadboardFriendly ? "Plugs into a breadboard" : "Joined with wires")}<div class="ins-image">${binPicture(item.def, item.props)}</div>
      <p class="ins-about">${PART_INFO[item.def.kind]?.about ?? ""}</p>${add}${section("Pins", pins)}`;
  }

  private severalHtml(): string {
    const ed = this.editor;
    const wires = ed.selectedWires();
    const parts = ed.selectedParts();
    const color = wires.every((w) => w.color === wires[0]?.color) ? (wires[0]?.color ?? null) : null;
    const locked = ed.selected.some((i) => i.type !== "wire") ? ed.selected.filter((i) => i.type !== "wire").every((i) => ed.isLocked(i)) : null;
    const names = parts.slice(0, 12).map((p) => `<li>${esc(ed.label(p))}</li>`).join("");
    return `${this.head("Several things", ed.describe(), locked)}
      ${wires.length ? section("Wires", swatches(color) + row("Shape", `${button("straight", "Straight")} ${button("curved", "Curved")}`)) : ""}
      ${parts.length ? section("Parts", `<ul class="ins-names">${names}${parts.length > 12 ? `<li>and ${parts.length - 12} more</li>` : ""}</ul>`) : ""}
      ${tips(["Drag any of them to move them all.", "The Rotate and Flip buttons turn them together.", "Shift + click takes one out of the selection."])}`;
  }

  private boardHtml(id: string): string {
    const b = this.editor.breadboard(id);
    if (!b) return "";
    const kinds = this.deps.breadboards.filter(([k]) => k !== "none");
    return `${this.head(esc(this.editor.breadboardLabel(b)), "Breadboard", b.locked === true)}
      <p class="ins-about">${BREADBOARD_ABOUT}</p>
      ${section("Settings", row("Size", `<select data-set="size">${kinds.map(([k, n]) => `<option value="${k}" title="${esc(n)}"${k === b.kind ? " selected" : ""}>${esc(n.replace(/ \(.*$/, ""))}</option>`).join("")}</select>`))}
      ${tips(["Drag its edge to move it with everything plugged into it.", "Delete removes it with its wires; the parts stay."])}`;
  }

  private endHtml(e: Endpoint): string {
    if (e.type === "hole") {
      const [board, hole] = e.hole.includes(":") ? (e.hole.split(":") as [string, string]) : ["bb1", e.hole];
      const b = this.editor.project.breadboards.length > 1 ? this.editor.breadboard(board) : undefined;
      return `hole ${esc(hole)}${b ? ` on ${esc(this.editor.breadboardLabel(b))}` : ""}`;
    }
    const p = this.editor.part(e.part);
    return `${esc(p ? this.editor.label(p) : e.part)}, pin ${esc(shortPin(e.pin))}`;
  }

  private wireHtml(w: Wire): string {
    return `${this.head("Wire", "")}
      ${section("Settings", swatches(w.color) + row("Shape", `${button("straight", "Straight")} ${button("curved", "Curved")}${w.points.length ? ` ${button("unbend", "Remove bends")}` : ""}`))}
      ${section("Connection", row("From", this.endHtml(w.from)) + row("To", this.endHtml(w.to)))}
      ${tips(["Drag its end to another hole.", "Drag the wire to bend it; hold Shift for a right angle."])}`;
  }

  /** Pins in words: "Arduino Uno D13, Resistor 1 2". */
  private pinNames(pins: string[]): string {
    const list = pins.map((k) => {
      const i = k.lastIndexOf(":");
      const p = this.editor.part(k.slice(0, i));
      return `${p ? this.editor.label(p) : k.slice(0, i)} pin ${shortPin(k.slice(i + 1))}`;
    });
    return esc(list.length > 5 ? `${list.slice(0, 5).join(", ")} and ${list.length - 5} more` : list.join(", "));
  }

  /** Each pin and what it is connected to. Of the big boards only the pins in use. */
  private pinsHtml(p: PlacedPart, def: PartDef): string {
    const conn = this.editor.connections;
    let hidden = 0;
    let joined = false;
    const rows = def.pins.flatMap((pin) => {
      const k = `${p.id}:${pin.name}`;
      const net = conn?.nets.find((n) => n.pins.includes(k));
      const hole = conn?.pinHoles[k];
      const own = new Set(def.joined.find((g) => g.includes(pin.name))?.map((q) => `${p.id}:${q}`) ?? [k]);
      const far = (net?.pins ?? []).filter((q) => !own.has(q));
      const ok = far.length > 0;
      joined ||= ok;
      if (!ok && def.pins.length > 10) {
        hidden++;
        return [];
      }
      const where = hole ? `hole ${hole.replace(/^bb\d+:/, "")}` : "";
      const text = ok ? this.pinNames(far) : where || net ? "nothing else yet" : "not connected";
      return [
        `<div class="ins-pin" data-pin="${esc(pin.name)}" title="${esc(pinTitle(def, pin.name))}"><i class="${ok ? "ok" : where ? "half" : ""}"></i><b>${esc(shortPin(pin.name))}</b><span>${where ? `<em>${where}</em> ` : ""}${text}</span></div>`,
      ];
    });
    const hint = conn?.hints.find((h) => h.part === p.id && (h.early || joined));
    if (hint) rows.unshift(`<p class="ins-hint">${esc(hint.text)}</p>`);
    if (hidden) rows.push(`<p class="muted ins-more">${hidden === def.pins.length ? "No pin is connected yet." : `${hidden} other pins are free.`}</p>`);
    return rows.join("");
  }

  private partHtml(p: PlacedPart): string {
    const def = this.editor.defs.get(p.kind);
    if (!def) return "";
    const name = `<input class="ins-name" data-set="name" value="${esc(this.editor.label(p))}" maxlength="40" spellcheck="false" aria-label="Name of this part" title="Click to give it your own name"/>`;
    return `${this.head(name, def.name, p.props.locked === "1")}
      <div class="ins-image">${partPicture(def, p)}</div>
      <p class="ins-about">${PART_INFO[def.kind]?.about ?? ""}</p>
      ${section("Settings", this.properties(p, def))}
      ${section("Connections", this.pinsHtml(p, def))}
      ${section("Label", this.labelHtml(p))}
      ${section(
        "Place",
        row("Position", `<input type="number" step="0.1" data-set="x" aria-label="From the left" value="${(p.x / 100).toFixed(2)}"/><input type="number" step="0.1" data-set="y" aria-label="From the top" value="${(p.y / 100).toFixed(2)}"/><span class="unit">in</span>`) +
          row("Angle", `<input type="number" step="any" data-set="angle" value="${p.rotation}"/><span class="unit">°</span>`) +
          (LEGS[p.kind] ? row("Legs", `${button("longer", "Longer")} ${button("shorter", "Shorter")}${p.legs ? ` ${button("straighten", "Normal", "Give the legs their normal shape again")}` : ""}`) : ""),
      )}`;
  }

  /** The coloured label beside the part. */
  private labelHtml(p: PlacedPart): string {
    if (!hasTag(p)) return row("", button("tag", "Add a label", "Write a label beside this part (F2)"));
    return (
      colorRow("tag", TAG_COLORS.map(([id, n, fill]) => [id, n, fill]), tagColor(p)[0]) +
      row("Size", select("tagSize", TAG_SIZES.map(([id, n]) => [id, n]), TAG_SIZES.find(([, , s]) => s === tagSize(p))?.[0] ?? "m")) +
      row("", `${button("tag", "Write in it", "F2")} ${button("untag", "Remove it")}`)
    );
  }

  private properties(p: PlacedPart, def: PartDef): string {
    const v = (k: string, d: string): string => p.props[k] ?? d;
    const code = runsCode(p.kind) ? row("Program", programText(p)) : "";
    switch (p.kind) {
      case "led":
        return row("Colour", select("color", Object.keys(LED_COLORS).map((c) => [c, `${c[0]?.toUpperCase()}${c.slice(1)}`]), v("color", "red")));
      case "resistor":
        return (
          row("Resistance", `<input list="e12" data-prop="ohms" value="${ohmsText(v("ohms", "220"))}" title="Type any value, such as 220, 4.7k or 1M"/><datalist id="e12">${E12.map((o) => `<option value="${ohmsText(o)}">`).join("")}</datalist>`) +
          row("Rating", "0.25 W, ±5%")
        );
      case "potentiometer":
        return (
          row("Value", select("ohms", ["1000", "10000", "50000", "100000"].map((o) => [o, ohmsText(o)]), v("ohms", "10000"))) +
          row("Knob", slider("position", v("position", "50"), "0", "100%"))
        );
      case "ldr":
        return row("Light", slider("light", v("light", "50"), "dark", "bright")) + row("Resistance", `about ${ohmsText(String(Math.round(10 ** (6 - (3.3 * Number(v("light", "50"))) / 100))))}`);
      case "hc-sr04":
        return row("Object", slider("distance", v("distance", "20"), "2 cm", "400 cm", 2, 400)) + row("Distance", `${esc(v("distance", "20"))} cm`);
      case "dht11":
        return (
          row("Temperature", slider("temp", v("temp", "25"), "0 °C", "50 °C", 0, 50)) +
          row("Humidity", slider("humidity", v("humidity", "60"), "20 %", "90 %", 20, 90)) +
          row("Reads", `${esc(v("temp", "25"))} °C, ${esc(v("humidity", "60"))} %`)
        );
      case "pir":
        return row("Movement", select("motion", [["0", "Nothing moves (OUT is LOW)"], ["1", "Someone moves (OUT is HIGH)"]], v("motion", "0")));
      case "ir-obstacle":
        return (
          row("Object", slider("distance", v("distance", "20"), "1 cm", "30 cm", 1, 30)) +
          row("Range", select("range", ["3", "5", "10", "15", "20"].map((x) => [x, `${x} cm (the blue trimmer)`]), v("range", "10"))) +
          row("Now", `object at ${esc(v("distance", "20"))} cm, OUT is ${Number(v("distance", "20")) <= Number(v("range", "10")) ? "LOW" : "HIGH"}`)
        );
      case "thermistor": {
        const t = Number(v("temp", "25"));
        const r = 10000 * Math.exp(3950 * (1 / (t + 273.15) - 1 / 298.15));
        return row("Heat", slider("temp", String(t), "0 °C", "100 °C")) + row("Resistance", `about ${ohmsText(String(Math.round(r)))} at ${t} °C`);
      }
      case "slide-switch":
      case "switch-spdt":
        return row("Position", select("on", [["0", "Left (middle joined to 1)"], ["1", "Right (middle joined to 2)"]], v("on", "0")));
      case "switch-spst":
        return row("Position", select("on", [["0", "Off (open)"], ["1", "On (closed)"]], v("on", "0")));
      case "switch-dpdt":
        return row("Position", select("on", [["0", "Left (joined to 1a and 1b)"], ["1", "Right (joined to 2a and 2b)"]], v("on", "0")));
      case "battery-9v":
        return row("Voltage", select("volts", ["1.5", "3", "3.7", "4.5", "6", "9", "12"].map((x) => [x, `${x} V`]), v("volts", "9")));
      case "cell-aa":
        return row("Voltage", "1.5 V, about 2 A at most");
      case "cell-18650":
        return row("Voltage", "3.7 V, about 5 A at most");
      case "power-bank-5v":
        return row("Voltage", "5 V, 2.1 A at most");
      case "dc-supply":
        return (
          row("Voltage", `<input type="number" min="0" max="30" step="0.1" data-prop="volts" value="${esc(v("volts", "5"))}"/><span class="unit">V</span>`) +
          row("Current limit", `<input type="number" min="0.01" max="5" step="0.01" data-prop="current" value="${esc(v("current", "1"))}"/><span class="unit">A</span>`)
        );
      case "lcd-i2c":
        return (
          row("Address", select("address", ["0x27", "0x3F", "0x20", "0x38"].map((a) => [a, a]), v("address", "0x27"))) +
          row("Line 1", `<input maxlength="16" data-prop="line1" value="${esc(v("line1", ""))}" placeholder="shown without a program"/>`) +
          row("Line 2", `<input maxlength="16" data-prop="line2" value="${esc(v("line2", ""))}" placeholder="shown without a program"/>`)
        );
      case "crystal":
        return (
          row("Frequency", select("mhz", ["11.0592", "12", "16", "20", "24", "8", "4"].map((m) => [m, `${m} MHz`]), v("mhz", "11.0592"))) +
          row("Which one?", "8051: 11.0592 MHz for exact serial speeds. ATmega: usually 16 MHz. The code is built for the speed chosen here.")
        );
      case "crystal-caps":
        return row("Frequency", select("mhz", ["16", "11.0592", "12", "20", "24", "8", "4"].map((m) => [m, `${m} MHz`]), v("mhz", "16")));
      case "atmega8":
      case "atmega16":
      case "atmega32":
      case "atmega128": {
        const power: Record<string, string> = {
          atmega8: "VCC (pin 7) and AVCC (pin 20) to +5 V, GND (pins 8 and 22) to ground",
          atmega16: "VCC (pin 10) and AVCC (pin 30) to +5 V, GND (pins 11 and 31) to ground",
          atmega32: "VCC (pin 10) and AVCC (pin 30) to +5 V, GND (pins 11 and 31) to ground",
          atmega128: "VCC (pins 21 and 52) and AVCC (pin 64) to +5 V, GND (pins 22, 53 and 63) to ground",
        };
        return (
          code +
          row("Power", power[p.kind] ?? "") +
          row(
            "Clock",
            select("clock", [["crystal", "External crystal on XTAL1/XTAL2"], ["rc8", "Internal 8 MHz"], ["rc1", "Internal 1 MHz (new chip)"]], v("clock", "crystal")),
          ) +
          row("Note", "The code is built for this clock. In AVR C, set F_CPU to the same speed.")
        );
      }
      case "dev-8051":
      case "dev-atmega8":
      case "dev-atmega16":
      case "dev-atmega128": {
        const is51 = p.kind === "dev-8051";
        const chips: Array<[string, string]> | null = is51
          ? [["at89s52", "AT89S52"], ["at89c52", "AT89C52"], ["at89s51", "AT89S51"], ["at89c51", "AT89C51"]]
          : p.kind === "dev-atmega16"
            ? [["atmega16", "ATmega16"], ["atmega32", "ATmega32"]]
            : null;
        const mhz = is51 ? ["11.0592", "12", "16", "20", "24"] : ["16", "8", "12", "20"];
        return (
          code +
          (chips ? row("Chip", select("chip", chips, v("chip", chips[0]?.[0] ?? ""))) : "") +
          row("Crystal", select("mhz", mhz.map((m) => [m, `${m} MHz`]), v("mhz", "16"))) +
          row("Power", "USB (5 V) while simulating, or 5 V on the 5V pin") +
          (is51 ? row("Note", "Use 11.0592 MHz for exact serial speeds.") : "")
        );
      }
      case "capacitor-ceramic":
        return row("Value", select("pf", [["22", "22 pF"], ["33", "33 pF"], ["100", "100 pF"], ["1000", "1 nF"], ["10000", "10 nF"], ["100000", "100 nF"]], v("pf", "22")));
      case "lcd-16x2":
        return row("Wiring", "VSS to GND, VDD to +5 V, V0 to a 10 kΩ potentiometer, RW to GND, A to +5 V and K to GND. D4 to D7 are enough.") + row("Contrast", "Turn the potentiometer on V0 if the text is faint.");
      case "oled-ssd1306":
        return row("Address", select("address", [["0x3C", "0x3C"], ["0x3D", "0x3D"]], v("address", "0x3C")));
      default:
        if (def.category === "chips") {
          return code + row("Power", "VCC (pin 40) and EA (pin 31) to +5 V, GND (pin 20) to ground") + row("Clock", "Crystal between XTAL1 and XTAL2, 22 pF from each to ground");
        }
        if (def.category === "boards") return code + row("Power", "USB while simulating");
        return "";
    }
  }

  // ---------- What the student changes ----------

  private onInput(t: HTMLElement): void {
    const p = this.part;
    if (!p || !(t instanceof HTMLInputElement) || t.type !== "range") return;
    if (!this.sliding) {
      this.sliding = true;
      this.editor.checkpoint();
    }
    this.editor.setProp(p.id, t.dataset.prop ?? "", t.value, false);
  }

  private onChange(t: HTMLElement): void {
    if (!(t instanceof HTMLInputElement || t instanceof HTMLSelectElement)) return;
    const ed = this.editor;
    const board = ed.selection?.type === "breadboard" ? ed.selection.id : null;
    if (t.dataset.set === "size" && board) ed.setBreadboardKind(board, t.value as BreadboardKind);
    const p = this.part;
    if (!p) return;
    if (this.sliding) {
      this.sliding = false;
      ed.endMove();
      return;
    }
    const n = Number(t.value);
    const bad = (): void => {
      t.classList.add("bad");
      t.title = "This value cannot be used.";
    };
    const { prop, set } = t.dataset;
    if (set === "name") {
      ed.setLabel(p.id, t.value);
      t.value = ed.label(p);
    } else if (set === "angle" && t.value !== "" && Number.isFinite(n)) this.deps.turn(p.id, n);
    else if ((set === "x" || set === "y") && t.value !== "" && Number.isFinite(n)) {
      ed.checkpoint();
      ed.movePart(p.id, set === "x" ? n * 100 : p.x, set === "y" ? n * 100 : p.y);
      ed.endMove();
    } else if (prop === "ohms" && p.kind === "resistor") {
      const ohms = parseOhms(t.value);
      if (ohms === null) return bad();
      ed.setProp(p.id, prop, String(ohms));
      t.value = ohmsText(String(ohms));
    } else if (prop && t.type === "number") {
      if (t.value === "" || !Number.isFinite(n)) return bad();
      const v = Math.min(Number((t as HTMLInputElement).max || n), Math.max(Number((t as HTMLInputElement).min || n), n));
      ed.setProp(p.id, prop, String(v));
      t.value = String(v);
    } else if (prop) ed.setProp(p.id, prop, t.value);
    else if (set) return bad();
    t.classList.remove("bad");
  }

  private onClick(t: HTMLElement): void {
    const b = t.closest<HTMLElement>("button");
    const ed = this.editor;
    const wires = ed.selectedWires().map((w) => w.id);
    const p = this.part;
    if (b?.dataset.color) this.deps.setWireColor(b.dataset.color);
    if (b?.dataset.tag && p) ed.setProps(p.id, { tagColor: b.dataset.tag });
    switch (b?.dataset.act) {
      case "tag":
        if (p) this.deps.editTag(p.id);
        break;
      case "untag":
        if (p) ed.setProps(p.id, { tag: null });
        break;
      case "lock": {
        const list = ed.selected.filter((i) => i.type !== "wire");
        ed.setLocked(list, !list.every((i) => ed.isLocked(i)));
        break;
      }
      case "straight":
      case "curved":
        ed.setWireCurved(wires, b.dataset.act === "curved");
        break;
      case "unbend":
        if (wires[0]) ed.setWirePoints(wires[0], []);
        break;
      case "longer":
      case "shorter":
        if (p) this.deps.stretchLegs(p.id, b.dataset.act === "longer");
        break;
      case "straighten":
        if (p) ed.resetLegs(p.id);
        break;
      case "code":
        if (p) this.deps.editCode(p.id);
        break;
      case "add":
        if (this.bin) this.deps.add(this.bin);
        break;
    }
  }

  // ---------- While simulating ----------

  private updateLive(part: PlacedPart | undefined): void {
    const sim = this.deps.sim();
    if (!sim || !part) {
      if (this.live.childNodes.length) this.live.replaceChildren();
      return;
    }
    const st: PartState | undefined = sim.parts[part.id];
    const def = this.editor.defs.get(part.kind);
    const pins = (def?.pins ?? []).map((pin) => [shortPin(pin.name), sim.pins[`${part.id}:${pin.name}`] ?? 0] as const);
    let html = "";
    if (st) {
      const state = st.burnt ? "BURNT OUT" : st.hot ? "too hot!" : part.kind === "led" && st.on ? `on, ${Math.round(st.level * 100)}% bright` : st.on ? "on" : "off";
      html += row("State", `<b class="${st.burnt || st.hot ? "warn" : st.on ? "good" : ""}">${state}</b>`);
      if (def?.category === "boards") html += row("Supplies", amps(st.current));
      else html += row("Voltage", volts(st.voltage)) + row("Current", amps(st.current)) + row("Power", `${(Math.abs(st.voltage * st.current) * 1000).toFixed(1)} mW`);
    }
    if (pins.length <= 8) html += pins.map(([n, v]) => row(`Pin ${esc(n)}`, volts(v))).join("");
    morph(this.live, section("Now, while simulating", html));
  }
}
