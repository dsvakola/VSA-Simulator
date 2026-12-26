// Small floating control that pops up when a student clicks an adjustable
// part while the simulation runs: shine light on an LDR, heat a thermistor,
// or turn a potentiometer's knob. The panel can be dragged by its title.
import type { Editor } from "../editor";
import { ohmsText } from "./parts";

interface ControlDef {
  prop: string;
  title: string;
  min: number;
  max: number;
  start: number;
  left: string;
  right: string;
  value: (v: number) => string;
  /** The line under the slider: the part's resistance, or what it does. */
  note: (v: number, props: Record<string, string>) => string;
  /** More sliders in the same panel (DHT11: humidity under temperature). */
  more?: ControlDef[];
}

const esc = (t: string): string => t.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const fmtOhms = (r: number): string => ohmsText(String(r >= 1000 ? Math.round(r / 10) * 10 : Math.round(r)));

export const CONTROLS: Record<string, ControlDef> = {
  ldr: {
    prop: "light",
    title: "Light on the LDR",
    min: 0,
    max: 100,
    start: 50,
    left: "🌑 dark",
    right: "bright ☀",
    value: (v) => `${v}% light`,
    note: (v) => `resistance ≈ ${fmtOhms(10 ** (6 - (3.3 * v) / 100))}`,
  },
  thermistor: {
    prop: "temp",
    title: "Heat on the thermistor",
    min: 0,
    max: 100,
    start: 25,
    left: "❄ cold",
    right: "hot 🔥",
    value: (v) => `${v} °C`,
    note: (v) => `resistance ≈ ${fmtOhms(10000 * Math.exp(3950 * (1 / (v + 273.15) - 1 / 298.15)))}`,
  },
  potentiometer: {
    prop: "position",
    title: "Potentiometer knob",
    min: 0,
    max: 100,
    start: 50,
    left: "0",
    right: "max",
    value: (v) => `${v}% turned`,
    note: (v, props) => `resistance ≈ ${fmtOhms((Number(props.ohms ?? "10000") * v) / 100)}`,
  },
  "hc-sr04": {
    prop: "distance",
    title: "Object in front",
    min: 2,
    max: 400,
    start: 20,
    left: "2 cm",
    right: "4 m",
    value: (v) => `object at ${v} cm`,
    note: (v) => `echo pulse ≈ ${Math.round(v * 58.3)} µs (pulseIn reads this)`,
  },
  dht11: {
    prop: "temp",
    title: "Air around the DHT11",
    min: 0,
    max: 50,
    start: 25,
    left: "0 °C",
    right: "50 °C",
    value: (v) => `temperature ${v} °C`,
    note: () => "DHT11 range: 0 to 50 °C",
    more: [
      {
        prop: "humidity",
        title: "",
        min: 20,
        max: 90,
        start: 60,
        left: "20 %",
        right: "90 %",
        value: (v) => `humidity ${v} %`,
        note: () => "DHT11 range: 20 to 90 % RH",
      },
    ],
  },
  pir: {
    prop: "motion",
    title: "Movement in front",
    min: 0,
    max: 1,
    start: 0,
    left: "still",
    right: "moving",
    value: (v) => (v ? "someone is moving" : "nothing moving"),
    note: (v) => (v ? "OUT is HIGH" : "OUT is LOW"),
  },
  "ir-obstacle": {
    prop: "distance",
    title: "Object in front",
    min: 1,
    max: 30,
    start: 20,
    left: "near",
    right: "far",
    value: (v) => `object at ${v} cm`,
    note: (v, props) =>
      v <= Number(props.range ?? "10") ? "object detected: OUT is LOW, OBS light on" : `nothing detected: OUT is HIGH (range ${props.range ?? "10"} cm)`,
  },
};

/** Space between the part and its control, and between the control and the edge (px). */
const GAP = 16;
const EDGE = 8;

export class ControlPopup {
  private node: HTMLDivElement | null = null;
  private partId: string | null = null;

  constructor(
    private readonly host: HTMLElement,
    private readonly editor: Editor,
  ) {
    // A click elsewhere on the workspace closes it.
    host.addEventListener(
      "pointerdown",
      (e) => {
        if (!(e.target as Element).closest(".sim-control")) this.close();
      },
      true,
    );
  }

  /** Opens the control for a part. `at` is the part's place on the screen: the
   *  control stands beside it, so that the part stays in sight. */
  open(partId: string, at: DOMRect): void {
    const p = this.editor.part(partId);
    const c = p ? CONTROLS[p.kind] : undefined;
    if (!p || !c) return;
    this.close();
    this.partId = partId;
    const sliders = [c, ...(c.more ?? [])];
    const box = document.createElement("div");
    box.className = "sim-control";
    box.innerHTML = `
      <div class="sc-head"><span>${c.title}</span><b>${esc(this.editor.label(p))}</b><button class="sc-close" title="Close (Esc)" aria-label="Close">×</button></div>
      ${sliders
        .map(
          (d) => `<div class="sc-body">
        <div class="sc-value"></div>
        <div class="sc-row"><span>${d.left}</span><input type="range" min="${d.min}" max="${d.max}" step="1"/><span>${d.right}</span></div>
        <div class="sc-ohms"></div>
      </div>`,
        )
        .join("")}`;
    this.host.appendChild(box);
    this.node = box;
    const r = this.host.getBoundingClientRect();
    const [w, h] = [box.offsetWidth, box.offsetHeight];
    const right = at.right - r.left + GAP;
    const left = at.left - r.left - GAP - w;
    let x = right + w <= r.width - EDGE ? right : left;
    let y = at.top + at.height / 2 - r.top - h / 2;
    if (x < EDGE) {
      // No room on either side: under the part, or over it.
      const under = at.bottom - r.top + GAP;
      x = at.left + at.width / 2 - r.left - w / 2;
      y = under + h <= r.height - EDGE ? under : at.top - r.top - GAP - h;
    }
    box.style.left = `${Math.max(EDGE, Math.min(x, r.width - w - EDGE))}px`;
    box.style.top = `${Math.max(EDGE, Math.min(y, r.height - h - EDGE))}px`;

    box.querySelectorAll<HTMLElement>(".sc-body").forEach((body, i) => {
      const d = sliders[i];
      if (!d) return;
      const range = body.querySelector("input") as HTMLInputElement;
      const value = Number(p.props[d.prop] ?? String(d.start));
      range.value = String(value);
      const show = (v: number): void => {
        const part = this.editor.part(partId);
        (body.querySelector(".sc-value") as HTMLElement).textContent = d.value(v);
        (body.querySelector(".sc-ohms") as HTMLElement).textContent = d.note(v, part?.props ?? {});
        range.style.setProperty("--fill", `${((v - d.min) / (d.max - d.min)) * 100}%`);
      };
      show(value);
      // One undo step for each drag of the slider.
      let sliding = false;
      range.addEventListener("input", () => {
        if (!sliding) this.editor.checkpoint();
        sliding = true;
        const v = Number(range.value);
        show(v);
        this.editor.setProp(partId, d.prop, String(v), false);
      });
      range.addEventListener("change", () => {
        if (sliding) this.editor.endMove();
        sliding = false;
      });
    });
    box.querySelector(".sc-close")?.addEventListener("click", () => this.close());

    // Drag the panel by its title bar.
    const head = box.querySelector(".sc-head") as HTMLElement;
    head.addEventListener("pointerdown", (e) => {
      if ((e.target as Element).closest(".sc-close")) return;
      e.preventDefault();
      const sx = e.clientX - box.offsetLeft;
      const sy = e.clientY - box.offsetTop;
      const move = (ev: PointerEvent): void => {
        box.style.left = `${Math.min(Math.max(0, ev.clientX - sx), r.width - 40)}px`;
        box.style.top = `${Math.min(Math.max(0, ev.clientY - sy), r.height - 30)}px`;
      };
      const up = (): void => {
        window.removeEventListener("pointermove", move);
        window.removeEventListener("pointerup", up);
      };
      window.addEventListener("pointermove", move);
      window.addEventListener("pointerup", up);
    });
  }

  /** Closes the control if its part is gone. */
  sync(): void {
    if (this.partId && !this.editor.part(this.partId)) this.close();
  }

  /** Closes the control. False if none was open. */
  close(): boolean {
    const open = this.node !== null;
    this.node?.remove();
    this.node = null;
    this.partId = null;
    return open;
  }
}
