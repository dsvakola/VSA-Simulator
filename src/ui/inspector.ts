// The Inspector panel (right side, under the parts bin), as in Fritzing:
// it shows the selected part or wire, its placement and properties, its
// connections and, while simulating, its voltage and current.
import type { BreadboardKind, PartDef, PartState, PlacedPart, SimResult, Wire } from "../api";
import type { Editor } from "../editor";
import type { Point } from "../geometry";
import { LEGS, LED_COLORS, drawPart, ohmsText } from "./parts";
import { LANG_NAMES, effectiveCode, langOf } from "../code";

export interface InspectorDeps {
  snap: (p: PlacedPart) => Point;
  sim: () => SimResult | null;
  wireColors: Array<[string, string]>;
  setWireColor: (color: string) => void;
  breadboards: Array<[BreadboardKind, string]>;
}

/** The program row: the language of the board's code, written in the Code tab. */
const programText = (p: PlacedPart): string =>
  effectiveCode(p) === null ? "from an older version (no code)" : `${LANG_NAMES[langOf(p)]} code, in the Code tab`;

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

const row = (label: string, control: string): string => `<div class="ins-row"><label>${label}</label><div class="ins-ctl">${control}</div></div>`;
const select = (prop: string, options: Array<[string, string]>, value: string): string =>
  `<select data-prop="${prop}">${options.map(([v, t]) => `<option value="${v}"${v === value ? " selected" : ""}>${esc(t)}</option>`).join("")}</select>`;
const slider = (prop: string, value: string, left: string, right: string): string =>
  `<div class="ins-slider"><span>${left}</span><input type="range" min="0" max="100" step="1" data-prop="${prop}" value="${value}"/><span>${right}</span></div>`;

export class Inspector {
  private lastKey = "";

  constructor(
    private readonly host: HTMLElement,
    private readonly editor: Editor,
    private readonly deps: InspectorDeps,
  ) {}

  /** Redraws when the selection or the part changed; otherwise only refreshes live values. */
  update(): void {
    const ed = this.editor;
    const sel = ed.selection;
    const part = sel?.type === "part" ? ed.part(sel.id) : undefined;
    const wire = sel?.type === "wire" ? ed.wire(sel.id) : undefined;
    const board = sel?.type === "breadboard" ? ed.breadboard(sel.id) : undefined;
    const key = JSON.stringify([sel, part, wire, board, ed.project.breadboards.length, ed.connections?.nets.length, this.deps.sim() !== null]);
    const typing = this.host.contains(document.activeElement) && document.activeElement?.tagName === "INPUT";
    if (key !== this.lastKey && !typing) {
      this.lastKey = key;
      if (part) this.showPart(part);
      else if (wire) this.showWire(wire);
      else if (board) this.showBreadboard(board.id);
      else this.showNothing();
    }
    this.updateLive(part);
  }

  private showNothing(): void {
    const p = this.editor.project;
    this.host.innerHTML = `
      <div class="ins-head"><div class="ins-title">Workspace</div><div class="ins-sub">Nothing selected</div></div>
      <section class="ins-sec"><h4>Contents</h4>
        ${row("breadboards", String(p.breadboards.length))}
        ${row("parts", String(p.parts.length))}
        ${row("wires", String(p.wires.length))}
      </section>
      <section class="ins-sec tips"><h4>Tips</h4>
        <ul>
          <li>Drag a breadboard and parts from the Parts bin onto the workspace.</li>
          <li>Click the edge of a breadboard to select it: drag to move it with its parts, Delete removes it.</li>
          <li>Drag from a hole or pin to another to add a wire.</li>
          <li>Drag the middle of a wire to bend it. Hold Shift for a right angle.</li>
          <li>Press <b>Simulate</b> to see the circuit work.</li>
        </ul>
      </section>`;
  }

  private showBreadboard(id: string): void {
    const b = this.editor.breadboard(id);
    if (!b) return;
    const kinds = this.deps.breadboards.filter(([k]) => k !== "none");
    this.host.innerHTML = `
      <div class="ins-head"><div class="ins-title">${esc(this.editor.breadboardLabel(b))}</div><div class="ins-sub">${esc(b.id.toUpperCase())}</div></div>
      <section class="ins-sec"><h4>Placement</h4>
        ${row("location", `${(b.x / 100).toFixed(2)}, ${(b.y / 100).toFixed(2)} in`)}
      </section>
      <section class="ins-sec"><h4>Properties</h4>
        ${row("size", `<select id="ins-bb">${kinds.map(([k, n]) => `<option value="${k}" title="${esc(n)}"${k === b.kind ? " selected" : ""}>${esc(n.replace(/ \(.*$/, ""))}</option>`).join("")}</select>`)}
      </section>
      <section class="ins-sec tips"><h4>Tips</h4>
        <ul>
          <li>Drag the breadboard by its edge to move it. The parts plugged into it move with it.</li>
          <li>Press Delete to remove it. Its wires go too; the parts stay. Ctrl+Z brings it back.</li>
        </ul>
      </section>`;
    const bb = this.host.querySelector<HTMLSelectElement>("#ins-bb");
    bb?.addEventListener("change", () => this.editor.setBreadboardKind(b.id, bb.value as BreadboardKind));
  }

  private showWire(w: Wire): void {
    const end = (e: Wire["from"]): string => {
      if (e.type === "hole") return `hole ${e.hole}`;
      const p = this.editor.part(e.part);
      return `${p ? this.editor.label(p) : e.part} ${e.pin.replace(/\.\d+$/, "")}`;
    };
    this.host.innerHTML = `
      <div class="ins-head"><div class="ins-title">Wire</div><div class="ins-sub">${esc(w.id.toUpperCase())}</div></div>
      <section class="ins-sec"><h4>Properties</h4>
        ${row("colour", `<div class="ins-swatches">${this.deps.wireColors
          .map(([n, c]) => `<button class="swatch${c === w.color ? " active" : ""}" data-color="${c}" title="${n}" style="--c:${c}"></button>`)
          .join("")}</div>`)}
        ${row("shape", `<select id="ins-shape"><option value="0"${w.curved ? "" : " selected"}>Straight</option><option value="1"${w.curved ? " selected" : ""}>Curved</option></select>`)}
        ${row("bends", `${w.points.length} ${w.points.length ? '<button class="mini-btn" id="ins-unbend">Remove</button>' : ""}`)}
      </section>
      <section class="ins-sec"><h4>Connections</h4>
        ${row("from", esc(end(w.from)))}
        ${row("to", esc(end(w.to)))}
      </section>
      <section class="ins-sec live" hidden><h4>Simulation</h4><div class="ins-live"></div></section>`;
    for (const b of this.host.querySelectorAll<HTMLButtonElement>(".swatch")) {
      b.addEventListener("click", () => this.deps.setWireColor(b.dataset.color ?? w.color));
    }
    const shape = this.host.querySelector<HTMLSelectElement>("#ins-shape");
    shape?.addEventListener("change", () => this.editor.setWireCurved(w.id, shape.value === "1"));
    this.host.querySelector("#ins-unbend")?.addEventListener("click", () => this.editor.setWirePoints(w.id, []));
  }

  private showPart(p: PlacedPart): void {
    const def = this.editor.defs.get(p.kind);
    if (!def) return;
    const label = this.editor.label(p);
    const conn = this.editor.connections;
    let connected = 0;
    for (const pin of def.pins) {
      const k = `${p.id}:${pin.name}`;
      const net = conn?.nets.find((n) => n.pins.includes(k));
      if (conn?.pinHoles[k] || (net && (net.pins.length > 1 || net.strips.length > 0))) connected++;
    }
    const m = 14;
    const image = `<svg viewBox="${-m} ${-m} ${def.width + 2 * m} ${def.height + 2 * m}" preserveAspectRatio="xMidYMid meet">${drawPart(def, p.props, p.legs)}</svg>`;
    this.host.innerHTML = `
      <div class="ins-head"><div class="ins-title">${esc(label)}</div><div class="ins-sub">${esc(p.id.toUpperCase())}</div></div>
      <div class="ins-image">${image}</div>
      <section class="ins-sec"><h4>Placement</h4>
        ${row("location", `<input type="number" step="0.1" id="ins-x" value="${(p.x / 100).toFixed(2)}"/><input type="number" step="0.1" id="ins-y" value="${(p.y / 100).toFixed(2)}"/><span class="unit">in</span>`)}
        ${row("rotation", `<input type="number" step="any" id="ins-rot" value="${p.rotation}"/><span class="unit">°</span>`)}
        ${row("flip", `${p.flipH ? "horizontal " : ""}${p.flipV ? "vertical" : ""}${!p.flipH && !p.flipV ? "none" : ""}`)}
        ${LEGS[p.kind] ? row("legs", p.legs ? '<span>stretched or bent</span> <button class="mini-btn" id="ins-legs">Straighten</button>' : "drag a leg end to stretch it") : ""}
      </section>
      <section class="ins-sec"><h4>Properties</h4>${this.properties(p, def)}</section>
      <section class="ins-sec"><h4>Connections</h4>
        ${row("conn.", `${connected} of ${def.pins.length} pins connected`)}
        ${row("type", def.breadboardFriendly ? "breadboard part" : "wired with jumper wires")}
      </section>
      <section class="ins-sec live" hidden><h4>Simulation</h4><div class="ins-live"></div></section>`;

    this.host.querySelector("#ins-legs")?.addEventListener("click", () => this.editor.resetLegs(p.id));

    // Placement edits.
    const move = (): void => {
      const x = Number((this.host.querySelector("#ins-x") as HTMLInputElement).value) * 100;
      const y = Number((this.host.querySelector("#ins-y") as HTMLInputElement).value) * 100;
      if (!Number.isFinite(x) || !Number.isFinite(y)) return;
      this.editor.checkpoint();
      this.editor.movePart(p.id, x, y);
      this.editor.endMove();
    };
    this.host.querySelector("#ins-x")?.addEventListener("change", move);
    this.host.querySelector("#ins-y")?.addEventListener("change", move);
    const rot = this.host.querySelector<HTMLInputElement>("#ins-rot");
    rot?.addEventListener("change", () => {
      const v = Number(rot.value);
      if (Number.isFinite(v)) this.editor.setRotation(p.id, v, this.deps.snap);
    });

    // Property edits: every control carries data-prop.
    for (const c of this.host.querySelectorAll<HTMLInputElement | HTMLSelectElement>("[data-prop]")) {
      const prop = c.dataset.prop ?? "";
      const apply = (): void => {
        let v = c.value;
        if (prop === "ohms" && p.kind === "resistor") {
          const n = parseOhms(v);
          if (n === null) {
            c.classList.add("bad");
            return;
          }
          v = String(n);
        }
        c.classList.remove("bad");
        this.editor.setProp(p.id, prop, v);
      };
      c.addEventListener("change", apply);
      if (c.type === "range") c.addEventListener("input", apply);
    }
  }

  private properties(p: PlacedPart, def: PartDef): string {
    const v = (k: string, d: string): string => p.props[k] ?? d;
    switch (p.kind) {
      case "led":
        return (
          row("colour", select("color", Object.keys(LED_COLORS).map((c) => [c, c[0]?.toUpperCase() + c.slice(1)]), v("color", "red"))) +
          row("package", "5 mm [THT]")
        );
      case "resistor":
        return (
          row("resistance", `<input list="e12" data-prop="ohms" value="${ohmsText(v("ohms", "220"))}"/><datalist id="e12">${E12.map((o) => `<option value="${ohmsText(o)}">`).join("")}</datalist>`) +
          row("power", "0.25 W") +
          row("tolerance", "±5%")
        );
      case "potentiometer":
        return (
          row("max. resistance", select("ohms", ["1000", "10000", "50000", "100000"].map((o) => [o, ohmsText(o)]), v("ohms", "10000"))) +
          row("knob", slider("position", v("position", "50"), "0", "100%"))
        );
      case "ldr":
        return row("light", slider("light", v("light", "50"), "dark", "bright")) + row("resistance", `about ${ohmsText(String(Math.round(10 ** (6 - (3.3 * Number(v("light", "50"))) / 100))))}`);
      case "hc-sr04":
        return (
          row("object at", `<div class="ins-slider"><span>2 cm</span><input type="range" min="2" max="400" step="1" data-prop="distance" value="${v("distance", "20")}"/><span>400 cm</span></div>`) +
          row("distance", `${v("distance", "20")} cm`)
        );
      case "dht11":
        return (
          row("temperature", `<div class="ins-slider"><span>0 °C</span><input type="range" min="0" max="50" step="1" data-prop="temp" value="${v("temp", "25")}"/><span>50 °C</span></div>`) +
          row("humidity", `<div class="ins-slider"><span>20 %</span><input type="range" min="20" max="90" step="1" data-prop="humidity" value="${v("humidity", "60")}"/><span>90 %</span></div>`) +
          row("reads", `${v("temp", "25")} °C, ${v("humidity", "60")} % RH`)
        );
      case "pir":
        return row("movement", select("motion", [["0", "Nothing moving (OUT LOW)"], ["1", "Someone moving (OUT HIGH)"]], v("motion", "0")));
      case "ir-sensor":
        return (
          row("object at", `<div class="ins-slider"><span>1 cm</span><input type="range" min="1" max="30" step="1" data-prop="distance" value="${v("distance", "20")}"/><span>30 cm</span></div>`) +
          row("range", select("range", ["3", "5", "10", "15", "20"].map((x) => [x, `${x} cm (set by the blue trimmer)`]), v("range", "10"))) +
          row("output", "LOW when an object is within range")
        );
      case "thermistor": {
        const t = Number(v("temp", "25"));
        const r = 10000 * Math.exp(3950 * (1 / (t + 273.15) - 1 / 298.15));
        return (
          row("heat", `<div class="ins-slider"><span>0 °C</span><input type="range" min="0" max="100" step="1" data-prop="temp" value="${t}"/><span>100 °C</span></div>`) +
          row("resistance", `about ${ohmsText(String(Math.round(r)))} (10 kΩ at 25 °C)`)
        );
      }
      case "slide-switch":
        return row("position", select("on", [["0", "Left (common to 1)"], ["1", "Right (common to 2)"]], v("on", "0")));
      case "switch-spst":
        return row("position", select("on", [["0", "Off (open)"], ["1", "On (closed)"]], v("on", "0")));
      case "switch-spdt":
        return row("position", select("on", [["0", "Left (common to 1)"], ["1", "Right (common to 2)"]], v("on", "0")));
      case "switch-dpdt":
        return row("position", select("on", [["0", "Left (commons to 1a and 1b)"], ["1", "Right (commons to 2a and 2b)"]], v("on", "0")));
      case "battery-9v":
        return row("voltage", select("volts", ["1.5", "3", "3.7", "4.5", "6", "9", "12"].map((x) => [x, `${x} V`]), v("volts", "9")));
      case "cell-aa":
        return row("voltage", "1.5 V") + row("type", "AA alkaline, about 2 A at most") + row("tip", "Wire cells + to − in series to add their voltages.");
      case "cell-18650":
        return row("voltage", "3.7 V") + row("type", "Li-ion 18650, 2500 mAh, about 5 A at most") + row("tip", "Two in series give 7.4 V, three give 11.1 V.");
      case "power-bank-5v":
        return row("voltage", "5 V (USB)") + row("type", "Power bank, 2.1 A at most") + row("use", "Powers logic ICs and 5 V modules.");
      case "dc-supply":
        return (
          row("voltage", `<input type="number" min="0" max="30" step="0.1" data-prop="volts" value="${esc(v("volts", "5"))}"/> V`) +
          row("current limit", `<input type="number" min="0.01" max="5" step="0.01" data-prop="current" value="${esc(v("current", "1"))}"/> A`) +
          row("tip", "Double-click the supply to set it. If the circuit asks for more than the limit, the supply holds the current and the CC light comes on.")
        );
      case "push-button":
      case "push-button-2pin":
        return row("use", "While simulating, press and hold it with the mouse.");
      case "lcd-i2c":
        return (
          row("line 1", `<input maxlength="16" data-prop="line1" value="${esc(v("line1", ""))}" placeholder="16 characters"/>`) +
          row("line 2", `<input maxlength="16" data-prop="line2" value="${esc(v("line2", ""))}" placeholder="16 characters"/>`) +
          row("address", select("address", ["0x27", "0x3F", "0x20", "0x38"].map((a) => [a, a]), v("address", "0x27"))) +
          row("note", "A running program replaces the two lines above with what it writes.")
        );
      case "crystal":
        return (
          row("frequency", select("mhz", ["11.0592", "12", "16", "20", "24", "8", "4"].map((m) => [m, `${m} MHz`]), v("mhz", "11.0592"))) +
          row(
            "tip",
            "8051: 11.0592 MHz gives exact serial baud rates (9600, 19200); 12 MHz gives 1 µs per machine cycle. ATmega: usually 16 MHz; the code is built for the speed chosen here.",
          )
        );
      case "atmega8":
      case "atmega16":
      case "atmega32":
      case "atmega128": {
        const prog = programText(p);
        const power: Record<string, string> = {
          atmega8: "VCC (pin 7) and AVCC (pin 20) to +5 V, GND (pins 8 and 22) to ground",
          atmega16: "VCC (pin 10) and AVCC (pin 30) to +5 V, GND (pins 11 and 31) to ground",
          atmega32: "VCC (pin 10) and AVCC (pin 30) to +5 V, GND (pins 11 and 31) to ground",
          atmega128: "VCC (pins 21 and 52) and AVCC (pin 64) to +5 V, GND (pins 22, 53 and 63) to ground",
        };
        return (
          row("power", power[p.kind] ?? "") +
          row(
            "clock",
            select(
              "clock",
              [
                ["crystal", "External crystal on XTAL1/XTAL2"],
                ["rc8", "Internal 8 MHz"],
                ["rc1", "Internal 1 MHz (new chip)"],
              ],
              v("clock", "crystal"),
            ),
          ) +
          row("tip", "The code in the Code tab is built for the clock chosen here. In AVR C, set F_CPU to the same speed.") +
          row("program", prog)
        );
      }
      case "crystal-caps":
        return (
          row("frequency", select("mhz", ["16", "11.0592", "12", "20", "24", "8", "4"].map((m) => [m, `${m} MHz`]), v("mhz", "16"))) +
          row("legs", "X, X and GND. The two 22 pF capacitors are built in: plug the two X legs into XTAL1 and XTAL2 and the GND leg into ground. Flip the part if GND is on the other side.")
        );
      case "dev-8051":
      case "dev-atmega8":
      case "dev-atmega16":
      case "dev-atmega128": {
        const prog = programText(p);
        const is51 = p.kind === "dev-8051";
        const chips: Array<[string, string]> | null = is51
          ? [["at89s52", "AT89S52"], ["at89c52", "AT89C52"], ["at89s51", "AT89S51"], ["at89c51", "AT89C51"]]
          : p.kind === "dev-atmega16"
            ? [["atmega16", "ATmega16"], ["atmega32", "ATmega32"]]
            : null;
        const mhz = is51 ? ["11.0592", "12", "16", "20", "24"] : ["16", "8", "12", "20"];
        return (
          (chips ? row("chip", select("chip", chips, v("chip", chips[0]?.[0] ?? ""))) : "") +
          row("crystal", select("mhz", mhz.map((m) => [m, `${m} MHz`]), v("mhz", "16"))) +
          row(
            "on board",
            is51
              ? "Crystal with two 22 pF capacitors, reset button, power LED, EA tied to +5 V"
              : "Crystal with two 22 pF capacitors, reset button with 10 kΩ pull-up, power LED, AVCC tied to +5 V",
          ) +
          row("power", "USB (5 V) while simulating, or 5 V on the 5V pin") +
          row("tip", is51 ? "Use 11.0592 MHz for exact serial baud rates." : "The code in the Code tab is built for the clock chosen here.") +
          row("program", prog)
        );
      }
      case "capacitor-ceramic":
        return row(
          "value",
          select("pf", [["22", "22 pF"], ["33", "33 pF"], ["100", "100 pF"], ["1000", "1 nF"], ["10000", "10 nF"], ["100000", "100 nF"]], v("pf", "22")),
        );
      case "lcd-16x2":
        return (
          row("wiring", "VSS to GND, VDD to +5 V, V0 to a 10 kΩ potentiometer, RW to GND, A to +5 V and K to GND. Use D4 to D7 for 4-bit mode.") +
          row("contrast", "Turn the potentiometer on V0 if the text is too faint or invisible.")
        );
      case "oled-ssd1306":
        return row("address", select("address", [["0x3C", "0x3C"], ["0x3D", "0x3D"]], v("address", "0x3C"))) + row("screen", "128 x 64 pixels, SSD1306 over I2C");
      default:
        if (def.category === "chips") {
          const prog = programText(p);
          return (
            row("power", "VCC (pin 40) to +5 V, GND (pin 20) to ground, EA (pin 31) to +5 V") +
            row("clock", "Crystal between XTAL1 and XTAL2, 22 pF from each to ground") +
            row("program", prog)
          );
        }
        if (def.category === "boards") {
          const prog = programText(p);
          return row("power", "USB (5 V) while simulating") + row("program", prog);
        }
        return row("family", def.name);
    }
  }

  /** Live voltage and current while the simulation runs. */
  private updateLive(part: PlacedPart | undefined): void {
    const sec = this.host.querySelector<HTMLElement>(".ins-sec.live");
    const box = this.host.querySelector<HTMLElement>(".ins-live");
    const sim = this.deps.sim();
    if (!sec || !box) return;
    const st: PartState | undefined = part && sim ? sim.parts[part.id] : undefined;
    if (!sim || !part) {
      sec.hidden = true;
      return;
    }
    sec.hidden = false;
    const def = this.editor.defs.get(part.kind);
    const pins = (def?.pins ?? []).map((pin) => [pin.name.replace(/\.\d+$/, ""), sim.pins[`${part.id}:${pin.name}`] ?? 0] as const);
    let state = "—";
    if (st) {
      state = st.burnt ? "BURNT OUT" : st.hot ? "too hot!" : st.on ? "on" : "off";
      if (part.kind === "led") state = st.burnt ? "BURNT OUT" : st.on ? `on, ${Math.round(st.level * 100)}% bright` : "off";
    }
    const rows: string[] = [];
    if (st) {
      rows.push(row("state", `<b class="${st.burnt || st.hot ? "warn" : st.on ? "good" : ""}">${state}</b>`));
      if (def?.category !== "boards") {
        rows.push(row("voltage", volts(st.voltage)));
        rows.push(row("current", amps(st.current)));
        rows.push(row("power", `${(Math.abs(st.voltage * st.current) * 1000).toFixed(1)} mW`));
      } else {
        rows.push(row("supplying", amps(st.current)));
      }
    }
    const pinRows = pins.length <= 8 ? pins.map(([n, v]) => row(`pin ${esc(n)}`, volts(v))).join("") : "";
    box.innerHTML = rows.join("") + pinRows;
  }
}
