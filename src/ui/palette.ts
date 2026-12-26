// The Parts bin, built from the Rust parts catalogue: groups of pictures with
// a strip to jump between them and a search box. Drag a picture onto the
// workspace, or double-click it. A click shows what the part is in the
// Inspector.
import type { BreadboardLayout, Category, PartDef } from "../api";
import { icons } from "./icons";
import { PART_INFO } from "./partinfo";
import { LED_COLORS } from "./parts";
import { binPicture } from "./views";

/** Something in the Parts bin. */
export type BinItem =
  | { type: "part"; name: string; def: PartDef; props: Record<string, string> }
  | { type: "breadboard"; name: string; title: string; layout: BreadboardLayout };

export interface BinHooks {
  /** A click: show what it is. */
  choose: (item: BinItem) => void;
  /** The pointer went down on it: it follows the pointer onto the workspace. */
  drag: (item: BinItem, e: PointerEvent) => void;
  /** Double-click or Enter: put it on the workspace. */
  add: (item: BinItem) => void;
}

/** Parts shown as several tiles, one for each common setting. */
const VARIANTS: Record<string, Array<{ name: string; props: Record<string, string> }>> = {
  led: Object.keys(LED_COLORS).map((c) => ({ name: `${c[0]?.toUpperCase()}${c.slice(1)} LED`, props: { color: c } })),
  crystal: [
    { name: "Crystal 16 MHz", props: { mhz: "16" } },
    { name: "Crystal 11.0592 MHz", props: { mhz: "11.0592" } },
  ],
  "crystal-caps": [
    { name: "Crystal 16 MHz, 22 pF", props: { mhz: "16" } },
    { name: "Crystal 11.0592 MHz, 22 pF", props: { mhz: "11.0592" } },
  ],
  "capacitor-ceramic": [{ name: "Ceramic capacitor", props: { pf: "22" } }],
};

interface Group {
  title: string;
  /** The part whose picture stands for the group in the strip. */
  sign: string;
  categories?: Category[];
  /** Parts from other categories, or the whole list in this order. */
  kinds?: string[];
}

const COMMON = ["arduino-uno", "breadboard", "led", "resistor", "push-button", "potentiometer", "ldr", "buzzer", "servo", "hc-sr04", "dht11", "lcd-i2c"];
const GROUPS: Group[] = [
  { title: "Most used", sign: "star", kinds: COMMON },
  { title: "Breadboards", sign: "breadboard", kinds: ["breadboards"] },
  { title: "Boards", sign: "arduino-uno", categories: ["boards"] },
  { title: "Basic parts", sign: "resistor", kinds: ["resistor", "capacitor-ceramic", "capacitor", "diode", "npn", "pnp"] },
  { title: "Buttons, knobs and switches", sign: "push-button", kinds: ["potentiometer"], categories: ["inputs"] },
  { title: "Lights", sign: "led", categories: ["lights"] },
  { title: "Displays", sign: "seven-segment", categories: ["displays"] },
  { title: "Sensors", sign: "hc-sr04", kinds: ["ldr", "thermistor"], categories: ["sensors"] },
  { title: "Sound and motion", sign: "servo", categories: ["motion"] },
  { title: "Power", sign: "battery-9v", categories: ["power"] },
  { title: "Chips and crystals", sign: "at89s52", kinds: ["74hc595", "crystal", "crystal-caps"], categories: ["chips"] },
];

/** A small picture of a breadboard: plastic, centre channels, rails and holes. */
export function breadboardIcon(l: BreadboardLayout): string {
  let s = `<rect x="0" y="0" width="${l.width}" height="${l.height}" fill="#e9e9e6" stroke="#b9b9b4" stroke-width="2"/>`;
  for (const y of [l.channelY, ...l.moreChannels]) s += `<rect x="0" y="${y}" width="${l.width}" height="${l.channelHeight}" fill="#cfcfca"/>`;
  for (const r of l.rails) s += `<line x1="14" x2="${l.width - 14}" y1="${r.lineY}" y2="${r.lineY}" stroke="${r.polarity === "positive" ? "#d33" : "#36c"}" stroke-width="2"/>`;
  s += `<path d="${l.holes.map((h) => `M${h.x - 2} ${h.y}h4`).join("")}" stroke="#555" stroke-width="4"/>`;
  const m = 6;
  return `<svg viewBox="${-m} ${-m} ${l.width + m * 2} ${l.height + m * 2}" preserveAspectRatio="xMidYMid meet" aria-hidden="true">${s}</svg>`;
}

export class PartsBin {
  private readonly list: HTMLElement;
  private readonly search: HTMLInputElement;
  private chosen: HTMLElement | null = null;

  constructor(
    host: HTMLElement,
    private readonly parts: PartDef[],
    private readonly breadboards: Array<Extract<BinItem, { type: "breadboard" }>>,
    private readonly hooks: BinHooks,
  ) {
    host.innerHTML = `
      <div class="palette-search">${icons.search}<input type="search" placeholder="Search parts: LED, light, motor…" aria-label="Search parts" spellcheck="false" /></div>
      <div class="palette-main"><nav class="palette-strip" aria-label="Groups of parts"></nav><div class="palette-groups"></div></div>`;
    this.list = host.querySelector(".palette-groups") as HTMLElement;
    this.search = host.querySelector("input") as HTMLInputElement;
    const strip = host.querySelector(".palette-strip") as HTMLElement;
    for (const g of GROUPS) this.addGroup(g, strip);
    this.search.addEventListener("input", () => this.filter());
    this.search.addEventListener("keydown", (e) => {
      if (e.key === "Escape" && this.search.value) {
        this.search.value = "";
        this.filter();
        e.preventDefault();
      } else if (e.key === "Enter" || e.key === "ArrowDown") {
        const first = [...this.list.querySelectorAll<HTMLElement>(".part-tile")].find((t) => t.offsetParent !== null);
        first?.focus();
        e.preventDefault();
      }
    });
    this.list.addEventListener("keydown", (e) => this.walk(e));
    // The mouse leaves the keyboard with the workspace.
    this.list.addEventListener("mousedown", (e) => {
      e.preventDefault();
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    });
  }

  /** Puts the keyboard in the search box. */
  focusSearch(): void {
    this.search.focus();
    this.search.select();
  }

  /** Something on the workspace was selected: no tile is chosen any more. */
  clear(): void {
    this.chosen?.classList.remove("chosen");
    this.chosen = null;
  }

  private itemsOf(g: Group): BinItem[] {
    const tiles = (p: PartDef): BinItem[] => (VARIANTS[p.kind] ?? [{ name: p.name, props: {} }]).map((v) => ({ type: "part", name: v.name, def: p, props: v.props }));
    const named = (g.kinds ?? []).flatMap((k): BinItem[] => {
      if (k === "breadboards") return this.breadboards;
      if (k === "breadboard") return this.breadboards.filter((b) => b.layout.kind === "half");
      const p = this.parts.find((q) => q.kind === k);
      // Among the most used parts each part has one tile.
      return p ? (g.kinds === COMMON ? tiles(p).slice(0, 1) : tiles(p)) : [];
    });
    const rest = this.parts.filter((p) => g.categories?.includes(p.category) && !g.kinds?.includes(p.kind));
    return [...named, ...rest.flatMap(tiles)];
  }

  private addGroup(g: Group, strip: HTMLElement): void {
    const items = this.itemsOf(g);
    if (!items.length) return;
    const section = document.createElement("section");
    section.className = "palette-group";
    if (g.kinds === COMMON) section.dataset.common = "1";
    section.innerHTML = `<h3>${icons.chevron}<span>${g.title}</span></h3><div class="palette-grid"></div>`;
    const grid = section.querySelector(".palette-grid") as HTMLElement;
    section.querySelector("h3")?.addEventListener("click", () => section.classList.toggle("collapsed"));
    for (const i of items) grid.appendChild(this.tile(i));
    this.list.appendChild(section);

    const jump = document.createElement("button");
    jump.title = g.title;
    jump.setAttribute("aria-label", g.title);
    const def = this.parts.find((p) => p.kind === g.sign);
    const board = this.breadboards.find((b) => b.layout.kind === "mini") ?? this.breadboards[0];
    jump.innerHTML = def ? binPicture(def) : g.sign === "breadboard" && board ? breadboardIcon(board.layout) : icons.star;
    jump.addEventListener("click", () => {
      if (this.search.value) {
        this.search.value = "";
        this.filter();
      }
      section.classList.remove("collapsed");
      this.list.scrollTo({ top: section.offsetTop - this.list.offsetTop });
    });
    strip.appendChild(jump);
  }

  private tile(item: BinItem): HTMLElement {
    const t = document.createElement("button");
    t.className = "part-tile";
    const part = item.type === "part" ? item : null;
    t.innerHTML = `<span class="tile-pic">${part ? binPicture(part.def, part.props) : item.type === "breadboard" ? breadboardIcon(item.layout) : ""}</span><span class="tile-name"></span>`;
    // A long word may be parted at the end of a line.
    (t.lastElementChild as HTMLElement).textContent = item.name.replace("Potentiometer", "Potentio\u00ADmeter").replace("breadboard", "bread\u00ADboard");
    t.title = `${item.type === "breadboard" ? item.title : item.name}. Drag it onto the workspace, or double-click to add it.`;
    t.dataset.words = `${item.name} ${part ? `${part.def.name} ${part.def.kind} ${PART_INFO[part.def.kind]?.words ?? ""}` : "breadboard protoboard board connection"}`.toLowerCase();
    t.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return;
      this.choose(t, item);
      this.hooks.drag(item, e);
    });
    t.addEventListener("focus", () => {
      if (t.matches(":focus-visible")) this.choose(t, item);
    });
    t.addEventListener("dblclick", () => this.hooks.add(item));
    t.addEventListener("keydown", (e) => {
      if (e.key !== "Enter") return;
      e.preventDefault();
      this.hooks.add(item);
    });
    return t;
  }

  private choose(t: HTMLElement, item: BinItem): void {
    if (this.chosen === t) return;
    this.clear();
    this.hooks.choose(item);
    this.chosen = t;
    t.classList.add("chosen");
  }

  /** Arrow keys go from tile to tile. */
  private walk(e: KeyboardEvent): void {
    const from = document.activeElement;
    const tiles = [...this.list.querySelectorAll<HTMLElement>(".part-tile")].filter((t) => t.offsetParent !== null);
    const at = tiles.findIndex((t) => t === from);
    if (at < 0) return;
    const box = (t: HTMLElement): DOMRect => t.getBoundingClientRect();
    const here = box(tiles[at] as HTMLElement);
    let to: HTMLElement | undefined;
    if (e.key === "ArrowRight") to = tiles[at + 1];
    else if (e.key === "ArrowLeft") to = tiles[at - 1];
    else if (e.key === "ArrowDown") to = tiles.slice(at + 1).find((t) => box(t).top > here.top + 4 && box(t).right > here.left + 4);
    else if (e.key === "ArrowUp") to = tiles.slice(0, at).reverse().find((t) => box(t).top < here.top - 4 && box(t).left < here.right - 4);
    else return;
    e.preventDefault();
    to?.focus();
  }

  private filter(): void {
    const words = this.search.value.trim().toLowerCase().split(/\s+/).filter(Boolean);
    this.list.querySelector(".palette-none")?.remove();
    let all = 0;
    for (const section of this.list.querySelectorAll<HTMLElement>(".palette-group")) {
      let shown = 0;
      for (const t of section.querySelectorAll<HTMLElement>(".part-tile")) {
        // The most used parts are also in their own group: not twice in a search.
        const match = words.length === 0 || (!section.dataset.common && words.every((w) => (t.dataset.words ?? "").includes(w)));
        t.hidden = !match;
        if (match) shown++;
      }
      section.hidden = shown === 0;
      if (words.length) section.classList.remove("collapsed");
      all += shown;
    }
    this.list.scrollTop = 0;
    if (!all) this.list.insertAdjacentHTML("beforeend", `<p class="palette-none muted">No part has this name. Try another word, such as light, sound or sensor.</p>`);
  }
}
