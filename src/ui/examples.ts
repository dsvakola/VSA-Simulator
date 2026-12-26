// File > Examples > All examples: a window to look through the ready-made
// circuits, by board or by searching.
import type { ExampleBoard } from "../api";
import { icons } from "./icons";

/** The board looked at last, for the next time. */
let lastBoard = "";

export function showExamples(boards: ExampleBoard[], open: (board: string, id: string) => void): void {
  const d = document.createElement("dialog");
  d.className = "examples";
  d.setAttribute("aria-label", "Examples");
  d.innerHTML = `
    <div class="help-bar"><strong>Examples</strong>
      <div class="palette-search">${icons.search}<input type="search" placeholder="Search all boards: LED, servo, display…" aria-label="Search examples" spellcheck="false"/></div>
      <button class="icon-btn" aria-label="Close" title="Close (Esc)">${icons.close}</button></div>
    <div class="ex-body"><div class="ex-boards" role="tablist" aria-label="Boards"></div><div class="ex-list"></div></div>
    <p class="ex-foot">Each example is a complete circuit with its program. It opens as a new project, so you can change it freely.</p>`;
  const $ = <T extends HTMLElement>(s: string): T => d.querySelector<T>(s) as T;
  const search = $<HTMLInputElement>("input");
  const tabs = $(".ex-boards");
  const list = $(".ex-list");
  let shown = boards.find((b) => b.id === lastBoard) ?? boards[0];

  const add = (b: ExampleBoard, i: ExampleBoard["items"][number], withBoard: boolean): void => {
    const row = document.createElement("button");
    row.className = "ex-item";
    row.innerHTML = `<b></b><span></span>`;
    (row.firstElementChild as HTMLElement).textContent = i.title;
    (row.lastElementChild as HTMLElement).textContent = `${withBoard ? `${b.name}. ` : ""}${i.about}`;
    row.addEventListener("click", () => {
      lastBoard = b.id;
      d.close();
      open(b.id, i.id);
    });
    list.appendChild(row);
  };
  const draw = (): void => {
    const words = search.value.trim().toLowerCase().split(/\s+/).filter(Boolean);
    tabs.replaceChildren(
      ...boards.map((b) => {
        const t = document.createElement("button");
        t.className = `ex-board${!words.length && b === shown ? " active" : ""}`;
        t.setAttribute("role", "tab");
        t.setAttribute("aria-selected", String(!words.length && b === shown));
        t.textContent = b.name;
        t.addEventListener("click", () => {
          shown = b;
          search.value = "";
          draw();
        });
        return t;
      }),
    );
    list.replaceChildren();
    list.scrollTop = 0;
    if (!words.length) for (const i of shown?.items ?? []) if (shown) add(shown, i, false);
    if (!words.length) return;
    for (const b of boards) {
      for (const i of b.items) {
        const text = `${b.name} ${i.title} ${i.about}`.toLowerCase();
        if (words.every((w) => text.includes(w))) add(b, i, true);
      }
    }
    if (!list.childElementCount) list.innerHTML = `<p class="muted">No example matches. Try another word, such as LED, motor or sensor.</p>`;
  };
  search.addEventListener("input", draw);
  $(".icon-btn").addEventListener("click", () => d.close());
  d.addEventListener("click", (e) => {
    if (e.target === d) d.close();
  });
  d.addEventListener("close", () => d.remove());
  draw();
  document.body.appendChild(d);
  d.showModal();
  search.focus();
}
