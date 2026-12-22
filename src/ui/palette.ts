// The parts palette on the left, built from the Rust parts catalogue.
// Drag a tile onto the workspace, or click it to drop it in the middle.
import type { Category, PartDef } from "../api";
import { icons } from "./icons";
import { LED_COLORS, paletteIcon } from "./parts";

/** Parts shown as several tiles, one for each common setting. */
const VARIANTS: Record<string, Array<{ name: string; props: Record<string, string> }>> = {
  led: Object.keys(LED_COLORS).map((c) => ({ name: `${c[0]?.toUpperCase()}${c.slice(1)} LED`, props: { color: c } })),
  crystal: [
    { name: "Crystal 16 MHz", props: { mhz: "16" } },
    { name: "Crystal 11.0592 MHz", props: { mhz: "11.0592" } },
  ],
  "crystal-caps": [
    { name: "Crystal 16 MHz with 22 pF capacitors", props: { mhz: "16" } },
    { name: "Crystal 11.0592 MHz with 22 pF capacitors", props: { mhz: "11.0592" } },
  ],
  "capacitor-ceramic": [{ name: "Ceramic capacitor 22 pF", props: { pf: "22" } }],
};

const GROUPS: Array<{ title: string; categories: Category[]; extra?: string[] }> = [
  { title: "Boards", categories: ["boards"] },
  { title: "Microcontroller chips", categories: ["chips"], extra: ["crystal", "crystal-caps", "capacitor-ceramic"] },
  { title: "Power", categories: ["power"] },
  { title: "Passive", categories: ["passive"] },
  { title: "Inputs", categories: ["inputs"] },
  { title: "Lights and displays", categories: ["lights", "displays"] },
  { title: "Sensors", categories: ["sensors"] },
  { title: "Sound and motion", categories: ["motion"] },
  { title: "Logic", categories: ["logic"] },
];

export function buildPalette(
  host: HTMLElement,
  parts: PartDef[],
  onPick: (kind: string, e: PointerEvent, props: Record<string, string>) => void,
): void {
  host.innerHTML = `
    <div class="palette-search">
      ${icons.search}
      <input type="search" placeholder="Search parts" aria-label="Search parts" spellcheck="false" />
    </div>
    <div class="palette-groups"></div>`;
  const list = host.querySelector<HTMLDivElement>(".palette-groups");
  const search = host.querySelector<HTMLInputElement>("input");
  if (!list || !search) return;

  for (const g of GROUPS) {
    const members = parts.filter((p) => g.categories.includes(p.category) || g.extra?.includes(p.kind));
    if (members.length === 0) continue;
    const section = document.createElement("section");
    section.className = `palette-group${g.title === "Boards" ? " boards" : ""}`;
    section.innerHTML = `<h3>${icons.chevron}<span>${g.title}</span></h3><div class="palette-grid"></div>`;
    const grid = section.querySelector<HTMLDivElement>(".palette-grid");
    section.querySelector("h3")?.addEventListener("click", () => section.classList.toggle("collapsed"));
    for (const p of members) {
      for (const v of VARIANTS[p.kind] ?? [{ name: p.name, props: {} }]) {
        const tile = document.createElement("button");
        tile.className = "part-tile";
        tile.title = `${v.name}: drag onto the workspace`;
        tile.dataset.name = `${v.name} ${p.name}`.toLowerCase();
        tile.innerHTML = `${paletteIcon(p, v.props)}<span>${v.name}</span>`;
        tile.addEventListener("pointerdown", (e) => {
          if (e.button !== 0) return;
          e.preventDefault();
          onPick(p.kind, e, v.props);
        });
        grid?.appendChild(tile);
      }
    }
    list.appendChild(section);
  }

  search.addEventListener("input", () => {
    const q = search.value.trim().toLowerCase();
    for (const section of list.querySelectorAll<HTMLElement>(".palette-group")) {
      let shown = 0;
      for (const tile of section.querySelectorAll<HTMLElement>(".part-tile")) {
        const match = q === "" || (tile.dataset.name ?? "").includes(q);
        tile.hidden = !match;
        if (match) shown++;
      }
      section.hidden = shown === 0;
    }
  });
}
