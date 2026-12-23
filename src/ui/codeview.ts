// The Code tab: one code editor for each board or chip that runs a program.
// Students type or paste their code here and press Simulate.
import { EditorState, Compartment, type Extension } from "@codemirror/state";
import {
  EditorView,
  crosshairCursor,
  drawSelection,
  dropCursor,
  highlightActiveLine,
  highlightActiveLineGutter,
  highlightSpecialChars,
  keymap,
  lineNumbers,
  rectangularSelection,
} from "@codemirror/view";
import {
  defaultKeymap,
  history,
  historyKeymap,
  indentLess,
  indentMore,
  indentWithTab,
  redo,
  selectAll,
  toggleComment,
  undo,
} from "@codemirror/commands";
import { lintGutter, setDiagnostics, type Diagnostic } from "@codemirror/lint";
import type { CodeMessage } from "../api";
import {
  HighlightStyle,
  StreamLanguage,
  bracketMatching,
  foldGutter,
  foldKeymap,
  indentOnInput,
  indentUnit,
  syntaxHighlighting,
} from "@codemirror/language";
import { gotoLine, highlightSelectionMatches, openSearchPanel, search, searchKeymap } from "@codemirror/search";
import { closeBrackets, closeBracketsKeymap } from "@codemirror/autocomplete";
import { cpp } from "@codemirror/lang-cpp";
import { python } from "@codemirror/lang-python";
import { tags as t } from "@lezer/highlight";
import type { PlacedPart } from "../api";
import type { Editor } from "../editor";
import { LANG_NAMES, effectiveCode, fileName, hint, langOf, langsFor, runsCode, template, type CodeLang } from "../code";
import { icons } from "./icons";
import { showContextMenu, type MenuItem } from "./menu";

/** Colours close to the Arduino IDE's light theme. */
const style = HighlightStyle.define([
  { tag: [t.keyword, t.controlKeyword, t.moduleKeyword, t.operatorKeyword], color: "#00979c" },
  { tag: [t.typeName, t.standard(t.typeName)], color: "#00979c" },
  { tag: [t.definitionKeyword, t.modifier], color: "#00979c" },
  { tag: [t.function(t.variableName), t.function(t.propertyName)], color: "#d35400" },
  { tag: [t.number, t.bool, t.atom], color: "#8a4fbf" },
  { tag: [t.string, t.character, t.special(t.string)], color: "#005c5f" },
  { tag: [t.comment, t.lineComment, t.blockComment], color: "#95a5a6", fontStyle: "italic" },
  { tag: [t.processingInstruction, t.meta], color: "#5e6d03" },
  { tag: [t.labelName], color: "#a04000", fontWeight: "bold" },
  { tag: [t.className], color: "#00979c" },
  { tag: t.invalid, color: "#c62828" },
]);

/** 8051 assembly (Keil A51): mnemonics, registers, numbers, labels and ; comments. */
const asm51 = StreamLanguage.define<{ start: boolean }>({
  name: "asm51",
  startState: () => ({ start: true }),
  token(stream, state) {
    if (stream.sol()) state.start = true;
    if (stream.eatSpace()) {
      state.start = false;
      return null;
    }
    if (stream.peek() === ";") {
      stream.skipToEnd();
      return "comment";
    }
    if (stream.match(/^'[^']*'?/) || stream.match(/^"[^"]*"?/)) return "string";
    if (stream.match(/^#?(0[0-9A-F]*H|[0-9][0-9A-F]*H|[01]+B|[0-9]+D?)\b/i)) return "number";
    if (stream.match(/^[A-Za-z_?][\w?]*:/)) {
      state.start = false;
      return "labelName";
    }
    if (stream.match(/^(ORG|END|EQU|DB|DW|DS|BIT|DATA|CODE|XDATA|IDATA|SET|USING|CSEG|DSEG|BSEG)\b/i)) return "meta";
    if (stream.match(/^(A|AB|B|C|DPTR|PC|R[0-7]|@R[01]|@DPTR|@A)\b/i)) return "typeName";
    if (stream.match(/^[A-Za-z_][\w.]*/)) {
      const word = stream.current().toUpperCase();
      if (MNEMONICS.has(word)) return "keyword";
      return "variableName";
    }
    stream.next();
    state.start = false;
    return null;
  },
  languageData: { commentTokens: { line: ";" } },
});

const MNEMONICS = new Set(
  "ACALL ADD ADDC AJMP ANL CJNE CLR CPL DA DEC DIV DJNZ INC JB JBC JC JMP JNB JNC JNZ JZ LCALL LJMP MOV MOVC MOVX MUL NOP ORL POP PUSH RET RETI RL RLC RR RRC SETB SJMP SUBB SWAP XCH XCHD XRL CALL".split(" "),
);

function language(lang: CodeLang): Extension {
  if (lang === "python") return [python(), indentUnit.of("    ")];
  if (lang === "asm51") return [asm51, indentUnit.of("        ")];
  return [cpp(), indentUnit.of("  ")];
}

const FONT_KEY = "codeFontSize";
const FONT_MIN = 9;
const FONT_MAX = 32;

export interface CodeViewHooks {
  setStatus: (msg: string, warn?: boolean) => void;
  simulate: () => void;
  /** Builds the shown board's code without running it. */
  check: () => void;
  label: (p: PlacedPart) => string;
}

export class CodeView {
  private view: EditorView;
  private states = new Map<string, EditorState>();
  private boardId: string | null = null;
  private readonly langSlot = new Compartment();
  private readonly fontSlot = new Compartment();
  private fontSize = 14;
  private lastTabs = "";
  /** Errors and warnings of each board's last build. */
  private messages = new Map<string, CodeMessage[]>();

  constructor(
    private readonly host: HTMLElement,
    private readonly editor: Editor,
    private readonly hooks: CodeViewHooks,
  ) {
    host.innerHTML = `
      <div class="code-tabs" role="tablist" aria-label="Boards"></div>
      <div class="code-bar">
        <span class="code-file"></span>
        <label class="code-lang">Language <select></select></label>
        <span class="spacer"></span>
        <button class="btn small code-find" type="button" title="Find and replace (Ctrl+F)">Find</button>
        <button class="btn small code-check" type="button" title="Build the code and look for mistakes, without running it (Ctrl+R)">Check</button>
        <button class="btn small code-run" type="button" title="Build the code and start the simulation, or stop it (F5)"><span class="run-start">${icons.simulate}<span>Simulate</span></span><span class="run-stop">${icons.stop}<span>Stop</span></span></button>
      </div>
      <div class="code-hint"></div>
      <div class="code-note" hidden></div>
      <div class="code-editor"></div>
      <div class="code-problems" hidden role="list" aria-label="Mistakes in the code"></div>
      <div class="code-empty" hidden>
        <p><b>No board yet.</b></p>
        <p>Place an Arduino Uno, Nano or Mega 2560, an ESP32 DevKit, an ESP8266 NodeMCU or a Raspberry Pi Pico W
        (Parts bin → Boards), or an 8051 or ATmega chip (Parts bin → Microcontroller chips). Its code appears here.</p>
      </div>`;
    try {
      const saved = Number(localStorage.getItem(FONT_KEY));
      if (saved >= FONT_MIN && saved <= FONT_MAX) this.fontSize = saved;
    } catch {
      // Use the normal size.
    }
    this.view = new EditorView({ parent: this.$(".code-editor"), state: EditorState.create({ doc: "" }) });
    this.view.dom.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      showContextMenu(this.menuItems(), e.clientX, e.clientY);
    });
    this.view.dom.addEventListener(
      "wheel",
      (e) => {
        if (!e.ctrlKey) return;
        e.preventDefault();
        this.zoom(e.deltaY < 0 ? 1 : -1);
      },
      { passive: false },
    );
    this.$<HTMLSelectElement>(".code-lang select").addEventListener("change", (e) => {
      this.setLang((e.target as HTMLSelectElement).value as CodeLang);
    });
    this.$(".code-run").addEventListener("click", () => this.hooks.simulate());
    this.$(".code-check").addEventListener("click", () => this.hooks.check());
    this.$(".code-find").addEventListener("click", () => {
      this.view.focus();
      openSearchPanel(this.view);
    });
  }

  private $<T extends HTMLElement = HTMLElement>(sel: string): T {
    const n = this.host.querySelector<T>(sel);
    if (!n) throw new Error(`Missing ${sel}`);
    return n;
  }

  private boards(): PlacedPart[] {
    return this.editor.project.parts.filter((p) => runsCode(p.kind));
  }

  /** The board whose code is shown. */
  get board(): PlacedPart | undefined {
    return this.boardId ? this.editor.part(this.boardId) : undefined;
  }

  /** Shows the code of this board the next time the tab is drawn. */
  select(id: string): void {
    if (this.editor.part(id) && runsCode(this.editor.part(id)?.kind ?? "")) {
      this.saveState();
      this.boardId = id;
      this.lastTabs = "";
    }
  }

  focus(): void {
    this.view.focus();
  }

  private saveState(): void {
    if (this.boardId) this.states.set(this.boardId, this.view.state);
  }

  private extensions(lang: CodeLang): Extension[] {
    return [
      lineNumbers(),
      lintGutter(),
      highlightActiveLineGutter(),
      highlightSpecialChars(),
      history(),
      foldGutter(),
      drawSelection(),
      dropCursor(),
      EditorState.allowMultipleSelections.of(true),
      indentOnInput(),
      syntaxHighlighting(style),
      bracketMatching(),
      closeBrackets(),
      rectangularSelection(),
      crosshairCursor(),
      highlightActiveLine(),
      highlightSelectionMatches(),
      search({ top: true }),
      keymap.of([
        ...closeBracketsKeymap,
        ...defaultKeymap,
        ...searchKeymap,
        ...historyKeymap,
        ...foldKeymap,
        indentWithTab,
        { key: "Mod-=", run: () => (this.zoom(1), true) },
        { key: "Mod-+", run: () => (this.zoom(1), true) },
        { key: "Mod--", run: () => (this.zoom(-1), true) },
        { key: "Mod-0", run: () => (this.zoom(0), true) },
      ]),
      this.langSlot.of(language(lang)),
      this.fontSlot.of(this.fontTheme()),
      EditorView.updateListener.of((u) => {
        if (u.docChanged && this.boardId) this.editor.setCode(this.boardId, { code: u.state.doc.toString() });
        if (u.selectionSet || u.docChanged || u.focusChanged) this.cursorStatus(u.view);
      }),
      EditorView.contentAttributes.of({ spellcheck: "false", autocorrect: "off", autocapitalize: "off" }),
    ];
  }

  private fontTheme(): Extension {
    return EditorView.theme({ "&": { fontSize: `${this.fontSize}px` } });
  }

  private cursorStatus(v: EditorView): void {
    if (!v.hasFocus) return;
    const b = this.board;
    if (!b) return;
    const head = v.state.selection.main.head;
    const line = v.state.doc.lineAt(head);
    const sel = v.state.selection.main;
    const chosen = sel.empty ? "" : ` · ${Math.abs(sel.to - sel.from)} characters selected`;
    this.hooks.setStatus(`Editing the code of ${this.hooks.label(b)} · Line ${line.number}, Column ${head - line.from + 1}${chosen}`);
  }

  private stateFor(b: PlacedPart): EditorState {
    const lang = langOf(b);
    const have = this.states.get(b.id);
    const code = effectiveCode(b) ?? "";
    if (have && have.doc.toString() === code) return have;
    return EditorState.create({ doc: code, extensions: this.extensions(lang) });
  }

  /** Shows the errors and warnings of a board's last build (an empty list clears them). */
  setMessages(id: string, list: CodeMessage[]): void {
    if (list.length) this.messages.set(id, list);
    else this.messages.delete(id);
    if (id === this.shownId) this.applyMessages();
  }

  /** Marks the messages in the code and lists them under the editor. */
  private applyMessages(): void {
    const id = this.shownId;
    const list = (id && this.messages.get(id)) || [];
    const doc = this.view.state.doc;
    const diags: Diagnostic[] = [];
    for (const m of list) {
      if (m.line < 1 || m.line > doc.lines) continue;
      const line = doc.line(m.line);
      const from = Math.min(line.to, line.from + Math.max(0, m.column - 1));
      // Underline the word at the place, or the whole line.
      const word = /^[\w.]+/.exec(doc.sliceString(from, line.to));
      const to = word && m.column > 0 ? from + word[0].length : line.to;
      diags.push({ from: m.column > 0 ? from : line.from, to: Math.max(to, from), severity: m.severity, message: m.message });
    }
    this.view.dispatch(setDiagnostics(this.view.state, diags));
    const box = this.$(".code-problems");
    box.hidden = list.length === 0;
    box.innerHTML = "";
    if (!list.length) return;
    const errors = list.filter((m) => m.severity === "error").length;
    const warnings = list.length - errors;
    const head = document.createElement("div");
    head.className = "code-problems-head";
    head.textContent = [errors ? `${errors} ${errors === 1 ? "mistake" : "mistakes"}` : "", warnings ? `${warnings} ${warnings === 1 ? "warning" : "warnings"}` : ""]
      .filter(Boolean)
      .join(", ") + (errors ? ". Correct the code and press Simulate again." : "");
    box.appendChild(head);
    for (const m of list) {
      const row = document.createElement("button");
      row.type = "button";
      row.className = `code-problem ${m.severity}`;
      row.setAttribute("role", "listitem");
      const where = m.line > 0 ? `Line ${m.line}${m.column > 0 ? `, column ${m.column}` : ""}: ` : "";
      row.textContent = `${m.severity === "error" ? "✖" : "⚠"} ${where}${m.message}`;
      row.title = m.line > 0 ? "Click to go to this line" : m.message;
      if (m.line > 0) {
        row.addEventListener("click", () => this.goTo(m.line, m.column));
      }
      box.appendChild(row);
    }
  }

  /** Puts the cursor on a line (and column) and shows it. */
  goTo(line: number, column = 1): void {
    const doc = this.view.state.doc;
    if (line < 1 || line > doc.lines) return;
    const l = doc.line(line);
    const pos = Math.min(l.to, l.from + Math.max(0, column - 1));
    this.view.dispatch({ selection: { anchor: pos }, effects: EditorView.scrollIntoView(pos, { y: "center" }) });
    this.view.focus();
  }

  /** Forgets the editors' undo history (a project was opened or closed). */
  reset(): void {
    this.messages.clear();
    this.states.clear();
    this.boardId = null;
    this.lastTabs = "";
  }

  /** Draws the tab. Cheap when nothing changed, so it can run on every change. */
  render(): void {
    const boards = this.boards();
    this.$(".code-empty").hidden = boards.length > 0;
    for (const sel of [".code-bar", ".code-hint", ".code-editor", ".code-tabs"]) this.$(sel).hidden = boards.length === 0;
    if (!boards.length) {
      this.$(".code-note").hidden = true;
      this.boardId = null;
      return;
    }
    // Pick the board: the one shown before, else the selected one, else the first.
    const selected = this.editor.selection?.type === "part" ? this.editor.part(this.editor.selection.id) : undefined;
    if (!this.board || !runsCode(this.board.kind)) {
      this.boardId = (selected && runsCode(selected.kind) ? selected : boards[0])?.id ?? null;
    }
    const b = this.board;
    if (!b) return;
    const lang = langOf(b);

    const tabsKey = JSON.stringify([b.id, boards.map((p) => [p.id, this.hooks.label(p), langOf(p)])]);
    if (tabsKey !== this.lastTabs) {
      this.lastTabs = tabsKey;
      const tabs = this.$(".code-tabs");
      tabs.innerHTML = "";
      for (const p of boards) {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = `code-tab${p.id === b.id ? " active" : ""}`;
        btn.setAttribute("role", "tab");
        btn.setAttribute("aria-selected", String(p.id === b.id));
        btn.textContent = this.hooks.label(p);
        btn.title = `${this.hooks.label(p)} · ${LANG_NAMES[langOf(p)]}`;
        btn.addEventListener("click", () => {
          this.select(p.id);
          this.render();
          this.view.focus();
        });
        btn.addEventListener("contextmenu", (e) => {
          e.preventDefault();
          e.stopPropagation();
          this.select(p.id);
          this.render();
          showContextMenu(this.tabMenu(p), e.clientX, e.clientY);
        });
        tabs.appendChild(btn);
      }
      const select = this.$<HTMLSelectElement>(".code-lang select");
      const langs = langsFor(b.kind);
      select.innerHTML = langs.map((l) => `<option value="${l}">${LANG_NAMES[l]}</option>`).join("");
      select.value = lang;
      select.disabled = langs.length < 2;
      this.$(".code-file").textContent = fileName(lang);
      this.$(".code-hint").textContent = hint(b, lang);
    }

    // The editor: switch to this board's code, or follow a change made elsewhere.
    const doc = effectiveCode(b) ?? "";
    if (this.view.state.doc.toString() !== doc || this.shownId !== b.id) {
      const next = this.stateFor(b);
      this.view.setState(next);
      this.shownId = b.id;
      this.applyMessages();
    }
    const note = this.$(".code-note");
    if (b.props.code === undefined && b.props.program) {
      note.hidden = false;
      note.textContent =
        "This board has a program from an older version of VSA Simulator, without its code. It still runs. Type or paste code here to replace it.";
    } else note.hidden = true;
  }

  private shownId: string | null = null;

  private setLang(lang: CodeLang): void {
    const b = this.board;
    if (!b || langOf(b) === lang) return;
    const before = langOf(b);
    const code = effectiveCode(b);
    // Starting code is swapped for the starting code of the other language.
    const unchanged = code === null || code.trim() === "" || code === template(b, before);
    this.saveState();
    this.states.delete(b.id);
    this.editor.setCode(b.id, unchanged ? { codeLang: lang, code: null } : { codeLang: lang });
    this.lastTabs = "";
    this.shownId = null;
    // Redraw everything: the Serial Monitor becomes the Shell for MicroPython.
    this.editor.notify(false);
    this.hooks.setStatus(
      unchanged
        ? `${this.hooks.label(b)} now uses ${LANG_NAMES[lang]}.`
        : `${this.hooks.label(b)} now uses ${LANG_NAMES[lang]}. Your code was kept: change it to ${LANG_NAMES[lang]} before you simulate.`,
    );
  }

  private zoom(step: number): void {
    this.fontSize = step === 0 ? 14 : Math.min(FONT_MAX, Math.max(FONT_MIN, this.fontSize + step));
    this.view.dispatch({ effects: this.fontSlot.reconfigure(this.fontTheme()) });
    try {
      localStorage.setItem(FONT_KEY, String(this.fontSize));
    } catch {
      // Not kept; the size still applies now.
    }
    this.hooks.setStatus(`Code text size ${this.fontSize} (Ctrl+mouse wheel to change, Ctrl+0 for normal).`);
  }

  private run(cmd: (v: EditorView) => boolean): () => void {
    return () => {
      this.view.focus();
      cmd(this.view);
    };
  }

  private copyText(text: string, what: string): void {
    navigator.clipboard
      .writeText(text)
      .then(() => this.hooks.setStatus(`${what} copied.`))
      .catch(() => this.hooks.setStatus("Could not copy. Select the text and press Ctrl+C.", true));
  }

  private menuItems(): MenuItem[] {
    const v = this.view;
    const sel = v.state.selection.main;
    const hasSel = (): boolean => !sel.empty;
    const selected = (): string => v.state.sliceDoc(sel.from, sel.to);
    return [
      { label: "Undo", shortcut: "Ctrl+Z", action: this.run(undo) },
      { label: "Redo", shortcut: "Ctrl+Y", action: this.run(redo) },
      "-",
      {
        label: "Cut",
        shortcut: "Ctrl+X",
        enabled: hasSel,
        action: () => {
          const text = selected();
          navigator.clipboard
            .writeText(text)
            .then(() => {
              v.dispatch({ changes: { from: sel.from, to: sel.to, insert: "" }, userEvent: "delete.cut" });
              v.focus();
            })
            .catch(() => this.hooks.setStatus("Could not cut. Press Ctrl+X instead.", true));
        },
      },
      { label: "Copy", shortcut: "Ctrl+C", enabled: hasSel, action: () => this.copyText(selected(), "Selected code") },
      {
        label: "Paste",
        shortcut: "Ctrl+V",
        action: () => {
          navigator.clipboard
            .readText()
            .then((text) => {
              v.dispatch(v.state.replaceSelection(text.replace(/\r\n?/g, "\n")), { userEvent: "input.paste", scrollIntoView: true });
              v.focus();
            })
            .catch(() => this.hooks.setStatus("Could not paste here. Click in the code and press Ctrl+V.", true));
        },
      },
      {
        label: "Delete",
        shortcut: "Del",
        enabled: hasSel,
        action: () => {
          v.dispatch({ changes: { from: sel.from, to: sel.to, insert: "" }, userEvent: "delete.selection" });
          v.focus();
        },
      },
      { label: "Select all", shortcut: "Ctrl+A", action: this.run(selectAll) },
      "-",
      { label: "Find and replace…", shortcut: "Ctrl+F", action: this.run(openSearchPanel) },
      { label: "Go to line…", shortcut: "Ctrl+Alt+G", action: this.run(gotoLine) },
      "-",
      { label: "Comment / uncomment lines", shortcut: "Ctrl+/", action: this.run(toggleComment) },
      { label: "Indent more", shortcut: "Tab", action: this.run(indentMore) },
      { label: "Indent less", shortcut: "Shift+Tab", action: this.run(indentLess) },
      "-",
      { label: "Copy all the code", action: () => this.copyText(v.state.doc.toString(), "All the code") },
      {
        label: "Text size",
        submenu: () => [
          { label: "Bigger", shortcut: "Ctrl+=", action: () => this.zoom(1) },
          { label: "Smaller", shortcut: "Ctrl+-", action: () => this.zoom(-1) },
          { label: "Normal", shortcut: "Ctrl+0", action: () => this.zoom(0) },
        ],
      },
      "-",
      { label: "Check the code", shortcut: "Ctrl+R", action: () => this.hooks.check() },
      {
        label: document.body.classList.contains("simulating") ? "Stop" : "Simulate",
        shortcut: "F5",
        action: () => this.hooks.simulate(),
      },
    ];
  }

  private tabMenu(p: PlacedPart): MenuItem[] {
    const langs = langsFor(p.kind);
    return [
      ...langs.map(
        (l): MenuItem => ({
          label: LANG_NAMES[l],
          checked: () => langOf(p) === l,
          enabled: () => langs.length > 1,
          action: () => this.setLang(l),
        }),
      ),
      "-",
      { label: "Copy all the code", action: () => this.copyText(effectiveCode(p) ?? "", "All the code") },
      {
        label: "Replace with the starting code",
        action: () => {
          // An edit in the editor, so Ctrl+Z brings the student's code back.
          this.select(p.id);
          this.render();
          const v = this.view;
          v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: template(p, langOf(p)) }, userEvent: "input.replace" });
          v.focus();
          this.hooks.setStatus(`${this.hooks.label(p)}: the starting code is back. Ctrl+Z brings your code back.`);
        },
      },
    ];
  }
}
