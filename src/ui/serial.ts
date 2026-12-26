// The Serial Monitor (the Shell for MicroPython) under the circuit: what the
// boards print, and a line to type to them. It stays a thin strip until there
// is something to read.
import { icons } from "./icons";
import { showContextMenu } from "./menu";
import { dragEdge, saved } from "./shell";

const HEIGHT = 150;
/** The monitor keeps the newest part of a long output. */
const LIMIT = 60000;
const KEEP = 40000;

const ENDINGS: Array<[string, string, string]> = [
  ["nl", "New line", "\n"],
  ["none", "No line ending", ""],
  ["cr", "Carriage return", "\r"],
  ["both", "Both NL and CR", "\r\n"],
];

export interface SerialHooks {
  setStatus: (text: string, kind?: "" | "warn" | "error") => void;
  /** Sends text to a board (null: the only one). False if no program runs. */
  send: (board: string | null, text: string) => boolean;
  /** The monitor was opened or closed. */
  onShown: () => void;
}

export class SerialMonitor {
  private readonly out = document.createTextNode("");
  private readonly body: HTMLPreElement;
  private readonly input: HTMLInputElement;
  private readonly to: HTMLSelectElement;
  /** Closed with ×: it does not open by itself again until it is opened. */
  private closed = false;
  private fresh = true;
  private python = false;
  private boardKey = "";
  /** Several boards print: text waiting for the end of its line, by board. */
  private waiting = new Map<string, string>();
  /** The board whose unfinished line is at the end of the output. */
  private open: string | null = null;
  private timer = 0;

  constructor(
    private readonly host: HTMLElement,
    private readonly hooks: SerialHooks,
  ) {
    host.innerHTML = `
      <div class="serial-grip" title="Drag to change the height (double-click: normal height)"></div>
      <div class="serial-head">
        <button class="serial-name" title="Show or hide the output">${icons.chevron}${icons.serial}<span class="serial-title">Serial Monitor</span></button>
        <span class="serial-note"></span><span class="spacer"></span>
        <button class="btn small serial-clear" title="Clear the output">Clear</button>
        <button class="icon-btn small-btn serial-close" title="Close (Ctrl+Shift+M)" aria-label="Close the Serial Monitor">${icons.close}</button>
      </div>
      <pre class="serial-body" tabindex="0"></pre>
      <form class="serial-send">
        <select class="serial-to" title="The board that gets the message" aria-label="Board" hidden></select>
        <input autocomplete="off" spellcheck="false" aria-label="Message to the board"/>
        <select class="serial-end" title="What is added after the message" aria-label="Line ending">${ENDINGS.map(([id, name]) => `<option value="${id}">${name}</option>`).join("")}</select>
        <button class="btn small">Send</button>
      </form>`;
    const $ = <T extends HTMLElement>(s: string): T => host.querySelector<T>(s) as T;
    this.body = $(".serial-body");
    this.input = $(".serial-send input");
    this.to = $(".serial-to");
    this.body.appendChild(this.out);
    $(".serial-name").addEventListener("click", () => this.expand(!this.expanded));
    $(".serial-close").addEventListener("click", () => this.show(false));
    $(".serial-clear").addEventListener("click", () => this.clear());
    $(".serial-send").addEventListener("submit", (e) => {
      e.preventDefault();
      const end = ENDINGS.find(([id]) => id === $<HTMLSelectElement>(".serial-end").value)?.[2] ?? "\n";
      if (this.hooks.send(this.to.hidden ? null : this.to.value, this.input.value + end)) this.input.value = "";
    });
    this.body.addEventListener("contextmenu", (e) => {
      const chosen = String(document.getSelection() ?? "");
      e.stopPropagation();
      e.preventDefault();
      showContextMenu(
        [
          { label: "Copy", shortcut: "Ctrl+C", enabled: () => chosen !== "", action: () => this.copy(chosen) },
          { label: "Copy all", enabled: () => !this.fresh, action: () => this.copy(this.out.data) },
          { label: "Select all", shortcut: "Ctrl+A", action: () => this.selectAll() },
          "-",
          { label: "Clear", enabled: () => !this.fresh, action: () => this.clear() },
        ],
        e.clientX,
        e.clientY,
      );
    });
    this.body.addEventListener("keydown", (e) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
        e.preventDefault();
        e.stopPropagation();
        this.selectAll();
      }
    });
    const stage = host.parentElement as HTMLElement;
    const height = (v: number): void => {
      const h = Math.min(Math.max(90, stage.clientHeight - 120), Math.max(90, v));
      stage.style.setProperty("--serial-h", `${h}px`);
      saved.set("serialHeight", h);
    };
    stage.style.setProperty("--serial-h", `${saved.get("serialHeight") ?? HEIGHT}px`);
    dragEdge(
      $(".serial-grip"),
      (e) => {
        this.expand(true);
        height(stage.getBoundingClientRect().bottom - e.clientY);
      },
      () => height(HEIGHT),
    );
    this.expand(false);
    this.reset();
  }

  // ---------- Showing ----------

  get shown(): boolean {
    return !document.body.classList.contains("no-serial");
  }

  private get expanded(): boolean {
    return !document.body.classList.contains("serial-strip");
  }

  private expand(on: boolean): void {
    document.body.classList.toggle("serial-strip", !on);
    if (on) this.body.scrollTop = this.body.scrollHeight;
  }

  /** Shows the monitor with its output, or closes it. */
  show(on: boolean): void {
    this.closed = !on;
    document.body.classList.toggle("no-serial", !on);
    if (on) this.expand(true);
    this.hooks.onShown();
  }

  toggle(): void {
    this.show(!this.shown || !this.expanded);
  }

  /** Something will be printed or was printed: open it, unless the student closed it. */
  private wake(): void {
    if (!this.closed && !this.expanded) this.expand(true);
  }

  // ---------- Output ----------

  /** The boards that run programs, and their language: names the monitor and
   *  offers a choice of board to type to. */
  setBoards(boards: Array<{ id: string; label: string; python: boolean }>): void {
    const key = JSON.stringify(boards);
    if (key === this.boardKey) return;
    this.boardKey = key;
    const py = boards.filter((b) => b.python).length;
    this.python = py > 0 && py === boards.length;
    const title = this.title(py, boards.length);
    (this.host.querySelector(".serial-title") as HTMLElement).textContent = title;
    this.input.placeholder = this.python ? "Type here and press Enter to send it to the program" : "Message to the board (press Enter to send it)";
    this.to.hidden = boards.length < 2;
    const was = this.to.value;
    this.to.replaceChildren(...boards.map((b) => new Option(b.label, b.id)));
    if (boards.some((b) => b.id === was)) this.to.value = was;
    if (this.fresh) this.reset();
  }

  private title(python: number, all: number): string {
    return python === 0 ? "Serial Monitor" : python === all ? "Shell" : "Serial Monitor / Shell";
  }

  get name(): string {
    return this.host.querySelector(".serial-title")?.textContent ?? "Serial Monitor";
  }

  /** Empties the monitor for a new run or project and shows what will appear in it. */
  reset(): void {
    window.clearTimeout(this.timer);
    this.waiting.clear();
    this.open = null;
    this.fresh = true;
    this.body.classList.remove("live");
    this.out.data = `What the program prints with ${this.python ? "print()" : "Serial.print()"} appears here.`;
  }

  /** A program starts. If its code prints something, the monitor opens at once. */
  start(prints: boolean): void {
    this.reset();
    if (prints) this.wake();
  }

  private clear(): void {
    this.reset();
    this.out.data = "";
  }

  /** Adds what a board printed. `label` is given when several boards print. */
  append(board: string, label: string | null, text: string): void {
    const clean = text.replace(/\r/g, "");
    if (!clean) return;
    if (label === null) {
      this.write(clean);
      return;
    }
    // Several boards: whole lines, each with the name of its board. A line
    // that is not finished waits a moment for its rest.
    const all = (this.waiting.get(board) ?? "") + clean;
    const cut = all.lastIndexOf("\n") + 1;
    if (cut) this.writeLines(board, label, all.slice(0, cut));
    if (cut < all.length) this.waiting.set(board, all.slice(cut));
    else this.waiting.delete(board);
    window.clearTimeout(this.timer);
    this.timer = window.setTimeout(() => {
      for (const [id, rest] of this.waiting) this.writeLines(id, id === board ? label : (this.nameOf(id) ?? id), rest);
      this.waiting.clear();
    }, 300);
  }

  private nameOf(id: string): string | null {
    return [...this.to.options].find((o) => o.value === id)?.text ?? null;
  }

  private writeLines(board: string, label: string, text: string): void {
    const goesOn = this.open === board;
    const start = this.open && !goesOn ? "\n" : "";
    const ends = text.endsWith("\n");
    const lines = (ends ? text.slice(0, -1) : text).split("\n");
    this.write(start + lines.map((l, i) => (i === 0 && goesOn ? l : `[${label}] ${l}`)).join("\n") + (ends ? "\n" : ""));
    this.open = ends ? null : board;
  }

  private write(text: string): void {
    this.wake();
    if (this.fresh) {
      this.out.data = "";
      this.fresh = false;
      this.body.classList.add("live");
    }
    const b = this.body;
    const atEnd = b.scrollTop + b.clientHeight >= b.scrollHeight - 6;
    this.out.appendData(text);
    if (this.out.length > LIMIT) {
      const rest = this.out.data.slice(-KEEP);
      this.out.data = rest.slice(rest.indexOf("\n") + 1);
    }
    if (atEnd) b.scrollTop = b.scrollHeight;
  }

  // ---------- Copying ----------

  private selectAll(): void {
    document.getSelection()?.selectAllChildren(this.body);
  }

  private copy(text: string): void {
    navigator.clipboard
      .writeText(text)
      .then(() => this.hooks.setStatus("The output is copied."))
      .catch(() => this.hooks.setStatus("Could not copy. Select the text and press Ctrl+C.", "warn"));
  }
}
