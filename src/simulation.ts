// Running the circuit: builds the code that changed, starts and stops the
// simulation, and shows what happens on the workspace, in the banner and in
// the Serial Monitor.
import {
  ESP_BOARDS,
  PROGRAM_BOARDS,
  boardClock,
  checkPython,
  chipKind,
  compileCancel,
  compileCode,
  errorText,
  esp8266FirmwareStatus,
  hasProgram,
  needsEsp8266Firmware,
  runInput,
  runPause,
  runSerial,
  runStart,
  runStop,
  runUpdate,
  simulate,
  type CompileResult,
  type PlacedPart,
  type PythonMistake,
  type RunOutput,
  type SimResult,
} from "./api";
import { LANG_NAMES, canBuild, codeHash, effectiveCode, langOf, prepareCode, runsCode } from "./code";
import type { Editor } from "./editor";
import type { CodeView } from "./ui/codeview";
import type { ControlPopup } from "./ui/control";
import { ensureEsp8266Firmware } from "./ui/firmware";
import { icons } from "./ui/icons";
import type { Inspector } from "./ui/inspector";
import type { Layout } from "./ui/layout";
import type { SerialMonitor } from "./ui/serial";
import { $, setStatus } from "./ui/shell";
import { buzz } from "./ui/sound";
import { TOGGLES, type Workspace } from "./ui/workspace";

const LED_KINDS = new Set(["led", "rgb-led", "rgb-led-2pin"]);
/** Volts the wrong way that show that an LED is the wrong way round. */
const REVERSED = -1.5;
/** Parts that a click changes while simulating, as they are named in the banner. */
const ADJUSTABLE: Record<string, string> = {
  potentiometer: "potentiometer",
  ldr: "LDR",
  thermistor: "thermistor",
  "hc-sr04": "ultrasonic sensor",
  dht11: "DHT11",
  pir: "PIR sensor",
  "ir-obstacle": "IR sensor",
};
/** Code that prints something: the Serial Monitor opens when it starts. */
const PRINTS = /\bSerial\d?\s*\.\s*(print|write)|\b(print|printf|puts|putchar)\s*\(|\bSBUF\b|\bUDR\d?\b/;

export interface SimulationDeps {
  editor: Editor;
  workspace: Workspace;
  layout: Layout;
  serial: SerialMonitor;
  codeView: CodeView;
  inspector: Inspector;
  controls: ControlPopup;
  /** No project is open (File > Close). */
  closed: () => boolean;
  soundOn: () => boolean;
}

export class Simulation {
  running = false;
  building = false;
  /** Parts that burnt out in this run; they stay broken until the next start. */
  readonly burnt = new Set<string>();
  /** LEDs that were lit in this run, and those that only got their voltage the wrong way. */
  private lit = new Set<string>();
  private reversed = new Set<string>();
  /** MicroPython programs that stopped with a mistake: board id and the message about it. */
  private stopped = new Map<string, string>();
  /** Board programs run (else only the circuit is solved). */
  private programs = false;
  private ms = 0;
  private ticket = 0;
  /** What was running when the programs started, to notice a change of code. */
  private ranWith = new Map<string, string>();
  /** A sentence about the last build, shown when the simulation starts. */
  private buildNote = "";
  private cardTimer = 0;
  /** The ESP8266 MicroPython firmware has been added (it is not shipped with the program). */
  private esp8266Ready = false;

  constructor(private readonly d: SimulationDeps) {
    esp8266FirmwareStatus()
      .then((s) => (this.esp8266Ready = s.present))
      .catch(() => undefined);
    $("#btn-sim").addEventListener("click", () => this.toggle());
    $("#build-stop").addEventListener("click", () => void compileCancel());
    $("#sim-banner").addEventListener("click", () => {
      if (this.halted) this.showLine(this.halted[0]);
    });
  }

  // ---------- Start and stop ----------

  /** Why the circuit cannot be simulated yet, or null if it can. */
  blocker(): string | null {
    if (this.d.closed()) return "No project is open. Use File > New or File > Open.";
    const parts = this.d.editor.project.parts;
    if (!parts.length) return "Nothing to simulate yet. Drag parts from the Parts bin onto the breadboard first.";
    const powered = parts.some((p) => {
      const c = this.d.editor.defs.get(p.kind)?.category;
      return c === "boards" || c === "power";
    });
    return powered ? null : "Add a power source first: a battery or an Arduino board.";
  }

  toggle(): void {
    if (this.building) void compileCancel();
    else if (this.running) this.stop();
    else this.start();
  }

  /** Builds the code that changed, then starts (again). */
  start(): void {
    if (this.building) return;
    if (this.running) this.stop();
    const why = this.blocker();
    if (why) {
      setStatus(why, "warn");
      return;
    }
    void this.build().then((ok) => {
      if (ok) this.begin();
    });
  }

  stop(): void {
    if (this.building) void compileCancel();
    if (!this.running) return;
    if (this.programs) void runStop();
    this.programs = false;
    this.running = false;
    this.ticket++;
    this.d.controls.close();
    this.d.workspace.pressed.clear();
    this.d.codeView.setChanged(false);
    this.showButton();
    this.show(null);
    setStatus("Simulation stopped.");
  }

  private begin(): void {
    const { editor, workspace, layout, serial } = this.d;
    // Make each board's program from the code in the Code tab.
    const stale = prepareCode(editor.project.parts);
    if (!this.esp8266Ready && needsEsp8266Firmware(editor.project)) {
      // MicroPython on the ESP8266 needs the firmware the student adds once.
      void this.askFirmware().then((ok) => {
        if (ok) this.start();
        else setStatus("The ESP8266 MicroPython program cannot run until its firmware is added (File > ESP8266 MicroPython firmware…).", "error");
      });
      return;
    }
    this.running = true;
    this.burnt.clear();
    this.lit.clear();
    this.reversed.clear();
    this.stopped.clear();
    workspace.pressed.clear();
    layout.showCircuit();
    this.showButton();
    this.programs = hasProgram(editor.project);
    if (stale.length) {
      const names = stale.map((b) => `${editor.label(b)} (${LANG_NAMES[langOf(b)]})`).join(", ");
      setStatus(`The code of ${names} cannot be built. ${stale.some((b) => b.props.program) ? "The last built program runs instead." : "That board runs no program."}`, "error");
    }
    if (!this.programs) {
      if (!stale.length) setStatus("Simulation running. Change the circuit and it updates at once.");
      void this.solve();
      return;
    }
    if (!stale.length) setStatus(`${this.buildNote}Program running on the board. Change the circuit and it updates at once.`);
    const boards = this.boards();
    for (const b of boards) if (langOf(b) === "python") this.d.codeView.setMessages(b.id, []);
    this.ranWith = new Map(boards.map((b) => [b.id, this.codeKey(b)]));
    this.ms = 0;
    serial.start(boards.some((b) => b.props.program && PRINTS.test(effectiveCode(b) ?? "")));
    runStart(editor.project, this.input(), (o) => this.onRun(o)).catch((e) => {
      this.stop();
      setStatus(errorText(e), "error");
    });
  }

  private boards(): PlacedPart[] {
    return this.d.editor.project.parts.filter((p) => PROGRAM_BOARDS.has(p.kind));
  }

  private codeKey(b: PlacedPart): string {
    return codeHash(langOf(b), effectiveCode(b) ?? "");
  }

  private input(): { pressed: string[]; burnt: string[] } {
    return { pressed: [...this.d.workspace.pressed], burnt: [...this.burnt] };
  }

  /** Asks for the ESP8266 firmware if it is not there yet. */
  async askFirmware(): Promise<boolean> {
    this.esp8266Ready = this.esp8266Ready || (await ensureEsp8266Firmware((text, warn) => setStatus(text, warn ? "error" : "")));
    return this.esp8266Ready;
  }

  firmwareAdded(): void {
    this.esp8266Ready = true;
  }

  // ---------- While it runs ----------

  /** The circuit changed: solve it again, or tell the running programs. */
  circuitChanged(): void {
    if (!this.running) return;
    const why = this.blocker();
    if (why) {
      this.stop();
      setStatus(why, "warn");
    } else if (this.programs !== hasProgram(this.d.editor.project)) this.start();
    else if (this.programs) runUpdate(this.d.editor.project).catch((e) => setStatus(errorText(e), "error"));
    else void this.solve();
  }

  /** The code changed: the running program is the old one until it is started again. */
  codeChanged(): void {
    const changed = this.running && this.programs && this.boards().some((b) => this.ranWith.has(b.id) && this.ranWith.get(b.id) !== this.codeKey(b));
    this.d.codeView.setChanged(changed);
  }

  /** A push button was pressed or released with the mouse. */
  press(id: string, down: boolean): void {
    if (down) this.d.workspace.pressed.add(id);
    else this.d.workspace.pressed.delete(id);
    this.d.workspace.render();
    if (!this.running) return;
    const { pressed, burnt } = this.input();
    if (this.programs) runInput(pressed, burnt).catch((e) => setStatus(errorText(e), "error"));
    else void this.solve();
  }

  /** Sends typed text to a board. False if no program runs. */
  send(board: string | null, text: string): boolean {
    const b = board ? this.d.editor.part(board) : this.boards().find((p) => p.props.program);
    if (!this.running || !this.programs || !b) {
      setStatus("Start the simulation first (F5): then the board gets what you type here.", "warn");
      return false;
    }
    runSerial(b.id, text).catch((e) => setStatus(errorText(e), "error"));
    return true;
  }

  /** Nobody is looking (the window is minimised): the programs wait. */
  pause(on: boolean): void {
    if (this.programs) runPause(on).catch(() => undefined);
  }

  private onRun(o: RunOutput): void {
    if (!this.running || !this.programs) return;
    this.ms = o.ms;
    const several = this.boards().filter((p) => p.props.program).length > 1;
    for (const [id, text] of Object.entries(o.serial)) {
      const p = this.d.editor.part(id);
      this.d.serial.append(id, several && p ? this.d.editor.label(p) : null, text);
    }
    if (o.faults[0]) setStatus(o.faults[0], "error");
    for (const [id, m] of Object.entries(o.mistakes)) this.programStopped(id, m);
    if (!this.running) return;
    if (!o.result) {
      this.tell(this.d.workspace.sim);
      return;
    }
    for (const [id, s] of Object.entries(o.result.parts)) if (s.burnt) this.burnt.add(id);
    this.show(o.result);
  }

  /** A MicroPython program stopped with a mistake: mark it in the code. */
  private programStopped(id: string, m: PythonMistake): void {
    const b = this.d.editor.part(id);
    if (!b) return;
    this.d.codeView.setMessages(id, [{ severity: "error", ...m }]);
    const name = this.d.editor.label(b);
    if (m.unreadable) {
      // It never started, just like code that cannot be built.
      this.stop();
      this.showLine(id);
      setStatus(`${name}: the code cannot start because of a mistake${m.line ? ` in line ${m.line}` : ""}.`, "error");
      return;
    }
    const text = `The program of ${name} stopped${m.line ? ` at line ${m.line}` : ""}. ${m.message}`;
    this.stopped.set(id, `${text}${m.line ? "\nClick here to see the line." : ""}`);
    setStatus(text, "error");
    this.show(this.d.workspace.sim);
  }

  /** The first program that stopped with a mistake: its board and the message. */
  private get halted(): [string, string] | undefined {
    return [...this.stopped].find(([id]) => this.d.editor.part(id));
  }

  /** Shows a board's code with the cursor on its first mistake. */
  private showLine(id: string): void {
    this.d.codeView.select(id);
    this.d.layout.showCode();
    this.d.codeView.showFirstMistake();
  }

  /** Solves a circuit that runs no program. */
  private async solve(): Promise<void> {
    const ticket = ++this.ticket;
    const { editor } = this.d;
    try {
      let r = await simulate(editor.project, this.input());
      if (ticket !== this.ticket || !this.running) return;
      // A part that burns stays broken for the rest of this run.
      const fresh = Object.entries(r.parts).filter(([id, s]) => s.burnt && !this.burnt.has(id));
      if (fresh.length) {
        for (const [id] of fresh) this.burnt.add(id);
        const { warnings } = r;
        r = await simulate(editor.project, this.input());
        if (ticket !== this.ticket || !this.running) return;
        r.warnings = [...new Set([...warnings, ...r.warnings])];
      }
      this.show(r);
    } catch (e) {
      setStatus(errorText(e), "error");
    }
  }

  // ---------- Showing it ----------

  private show(r: SimResult | null): void {
    const { editor, workspace, inspector } = this.d;
    workspace.sim = r;
    workspace.render();
    inspector.update();
    const buzzers = r ? Object.entries(r.parts).filter(([id, s]) => s.on && editor.part(id)?.kind === "buzzer") : [];
    buzz(this.d.soundOn() && buzzers.length ? Math.max(...buzzers.map(([, s]) => s.level)) : 0);
    this.tell(r);
  }

  /** The line over the circuit: the program time, or what is wrong. */
  private tell(r: SimResult | null): void {
    const { editor } = this.d;
    const banner = $("#sim-banner");
    banner.hidden = r === null;
    if (!r) return;
    const say = (kind: string, text: string, all = ""): void => {
      if (banner.textContent === text && banner.className === `sim-banner ${kind}`) return;
      banner.className = `sim-banner ${kind}`;
      banner.textContent = text;
      banner.title = all;
    };
    const { halted } = this;
    if (halted) {
      say("warn link", `⚠ ${halted[1]}`);
      return;
    }
    const more = (list: string[]): string => `${list[0]}${list.length > 1 ? `  (+${list.length - 1} more)` : ""}`;
    const hints = this.hints(r);
    if (r.warnings.length) say("warn", `⚠ ${more(r.warnings)}`, r.warnings.join("\n"));
    else if (hints.length) say("hint", `💡 ${more(hints)}`, hints.join("\n"));
    else {
      const kinds = new Set(editor.project.parts.map((p) => p.kind));
      const leds = Object.entries(r.parts).filter(([id, s]) => s.on && LED_KINDS.has(editor.part(id)?.kind ?? "")).length;
      const ledText = [...kinds].some((k) => LED_KINDS.has(k)) ? ` · ${leds} LED${leds === 1 ? "" : "s"} on` : "";
      say("ok", `${this.programs ? `Program running · ${(this.ms / 1000).toFixed(1)} s` : "Simulating"}${ledText}.${this.mouseHints(kinds)}`);
    }
  }

  /** Likely wiring mistakes: from the wiring itself, and LEDs the wrong way round. */
  private hints(r: SimResult): string[] {
    const { editor } = this.d;
    const list = (editor.connections?.hints ?? []).map((h) => h.text);
    for (const [id, s] of Object.entries(r.parts)) {
      const p = editor.part(id);
      if (p?.kind !== "led" && p?.kind !== "rgb-led-2pin") continue;
      if (s.on) this.lit.add(id);
      else if (s.voltage < REVERSED) this.reversed.add(id);
      if (this.reversed.has(id) && !this.lit.has(id)) {
        list.push(`${editor.label(p)} is the wrong way round: its long leg (+) must be on the plus side. Right-click it and choose Flip horizontal.`);
      }
    }
    return list;
  }

  /** What the student can work with the mouse in this circuit. */
  private mouseHints(kinds: Set<string>): string {
    const hints: string[] = [];
    if (kinds.has("push-button") || kinds.has("push-button-2pin")) hints.push("hold a push button down with the mouse");
    if ([...TOGGLES].some((k) => kinds.has(k))) hints.push("click a switch to flip it");
    const adjustable = Object.keys(ADJUSTABLE).filter((k) => kinds.has(k)).map((k) => ADJUSTABLE[k]);
    if (adjustable.length) hints.push(`click the ${adjustable.join(", ")} to change it`);
    if (kinds.has("dc-supply")) hints.push("drag the supply knobs to set volts and current");
    const t = hints.join("; ");
    return t ? ` ${t.charAt(0).toUpperCase()}${t.slice(1)}.` : "";
  }

  /** The Simulate button, and whether it can be pressed. */
  showButton(): void {
    const b = $<HTMLButtonElement>("#btn-sim");
    const state = this.building ? "compiling" : this.running ? "running" : "";
    const why = this.running || this.building ? null : this.blocker();
    b.disabled = why !== null;
    b.title = why ?? (this.building ? "Building the code. Click to stop (F5)." : this.running ? "Stop the simulation (F5 or Esc)" : "Start the simulation (F5)");
    if (b.dataset.state === state) return;
    b.dataset.state = state;
    b.className = `sim-toggle ${state}`;
    b.innerHTML = this.building
      ? `<span class="build-spin small" aria-hidden="true"></span><span>Building…</span>`
      : this.running
        ? `${icons.stop}<span>Stop</span>`
        : `${icons.simulate}<span>Simulate</span>`;
    document.body.classList.toggle("simulating", this.running);
    document.body.classList.toggle("building", this.building);
  }

  // ---------- Building the code ----------

  private showBuilding(on: boolean): void {
    this.building = on;
    this.showButton();
    const card = $("#build-card");
    window.clearTimeout(this.cardTimer);
    card.hidden = true;
    if (!on) return;
    $("#build-title").textContent = "Building the code";
    $("#build-step").textContent = "Starting…";
    $("#build-bar").classList.add("indeterminate");
    $("#build-fill").style.width = "";
    // A quick build does not flash the card.
    this.cardTimer = window.setTimeout(() => (card.hidden = false), 250);
  }

  /** Keeps a built program on its board. Derived settings: the project is not marked changed. */
  private keepProgram(b: PlacedPart, code: string, r: CompileResult): void {
    if (!r.program) return;
    const lang = langOf(b);
    b.props.program = r.program;
    b.props.programOf = codeHash(lang, code);
    b.props.programName = ESP_BOARDS.has(b.kind) ? "sketch.ino.bin" : lang === "asm51" ? "main.a51.hex" : lang === "avrc" || lang === "c51" ? "main.c.hex" : "sketch.ino.hex";
    b.props.programBytes = String(r.flash);
    b.props.programHz = String(r.hz);
    b.props.programFor = chipKind(b);
  }

  /** Builds one board's code; returns the result, or null if the build could not run. */
  private async buildBoard(b: PlacedPart): Promise<CompileResult | null> {
    const code = effectiveCode(b) ?? "";
    const name = this.d.editor.label(b);
    setStatus(`${name}: building the code…`);
    $("#build-title").textContent = `Building the code of ${name}`;
    let done = false;
    try {
      const r = await compileCode(this.d.editor.project, b.id, langOf(b), code, (e) => {
        // The last steps can be told after the build has ended.
        if (done) return;
        const pct = Math.round(e.share * 100);
        $("#build-step").textContent = `${e.text}… ${pct} %`;
        $("#build-bar").classList.remove("indeterminate");
        $("#build-fill").style.width = `${pct}%`;
        setStatus(`${name}: ${e.text}… ${pct} %`);
      });
      done = true;
      this.d.codeView.setMessages(b.id, r.messages);
      if (r.ok) this.keepProgram(b, code, r);
      return r;
    } catch (e) {
      done = true;
      setStatus(`${name}: ${errorText(e)}`, "error");
      return null;
    }
  }

  /** The boards whose code must be built before they run: changed code, another
   *  chip or a changed clock. */
  private async boardsToBuild(): Promise<PlacedPart[]> {
    const { project } = this.d.editor;
    const list = prepareCode(project.parts).filter(canBuild);
    for (const b of project.parts) {
      if (!canBuild(b) || list.includes(b) || !b.props.program || !b.props.code?.trim()) continue;
      const hz = b.props.programHz ? await boardClock(project, b.id).catch(() => null) : null;
      if ((b.props.programFor && b.props.programFor !== chipKind(b)) || (hz && Math.round(hz) !== Number(b.props.programHz))) list.push(b);
    }
    return list;
  }

  /** Shows the first mistake in a board's code. */
  private showMistake(b: PlacedPart, r: CompileResult): void {
    this.d.codeView.select(b.id);
    this.d.layout.showCode();
    this.d.codeView.showFirstMistake();
    setStatus(`${this.d.editor.label(b)}: ${r.summary}`, "error");
  }

  /** Builds the code that changed. False if there were mistakes (they are shown in the Code tab). */
  private async build(): Promise<boolean> {
    const { editor, codeView, layout } = this.d;
    // A board whose code was emptied runs nothing: say so instead of running an old program.
    const empty = editor.project.parts.find((b) => canBuild(b) && b.props.code !== undefined && !b.props.code.trim());
    if (empty) {
      codeView.select(empty.id);
      layout.showCode();
      codeView.focus();
      setStatus(`The code of ${editor.label(empty)} is empty. Write or paste a program, then press Simulate.`, "error");
      return false;
    }
    const list = await this.boardsToBuild();
    this.buildNote = "";
    if (!list.length) return true;
    this.showBuilding(true);
    try {
      for (const b of list) {
        const r = await this.buildBoard(b);
        if (r && !r.ok) this.showMistake(b, r);
        if (!r?.ok) return false;
        this.buildNote = list.length === 1 ? `${r.summary} ` : "";
      }
      return true;
    } finally {
      this.showBuilding(false);
    }
  }

  /** Check for MicroPython: is the code written as Python needs it? */
  private async checkPython(b: PlacedPart, name: string): Promise<void> {
    try {
      const m = await checkPython(b.kind, effectiveCode(b) ?? "");
      this.d.codeView.setMessages(b.id, m ? [{ severity: "error", ...m }] : []);
      if (m) this.showLine(b.id);
      setStatus(
        m ? `${name}: a mistake was found${m.line ? ` in line ${m.line}` : ""}.` : `${name}: the code is written correctly. Press Simulate to see what it does.`,
        m ? "error" : "",
      );
    } catch (e) {
      setStatus(errorText(e), "error");
    }
  }

  /** Check: builds the shown board's code without running it. */
  async check(): Promise<void> {
    if (this.building) return;
    const b = this.d.codeView.board ?? this.boards()[0];
    if (!b || !runsCode(b.kind)) {
      setStatus("Place a board first: its code is checked here.", "warn");
      return;
    }
    const name = this.d.editor.label(b);
    if (langOf(b) === "python") {
      await this.checkPython(b, name);
      return;
    }
    prepareCode(this.d.editor.project.parts);
    this.showBuilding(true);
    try {
      const r = await this.buildBoard(b);
      if (r && !r.ok) this.showMistake(b, r);
      else if (r) setStatus(`${name}: no mistakes. ${r.summary}`);
    } finally {
      this.showBuilding(false);
    }
  }
}
