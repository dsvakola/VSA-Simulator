// The Code view: one code editor for each board or chip that runs a program.
// Students type or paste their code here and press Simulate. The editor helps
// beginners: it suggests words and explains them, repairs pasted code, shows
// what the pins are joined to, and lists the mistakes in plain words.
import {
  acceptCompletion,
  autocompletion,
  closeBrackets,
  closeBracketsKeymap,
  closeCompletion,
  completionKeymap,
  completionStatus,
  currentCompletions,
  moveCompletionSelection,
  selectedCompletion,
  selectedCompletionIndex,
  setSelectedCompletion,
  snippet,
  type Completion,
  type CompletionContext,
  type CompletionResult,
} from "@codemirror/autocomplete";
import {
  defaultKeymap,
  history,
  historyKeymap,
  indentLess,
  indentMore,
  indentWithTab,
  redo,
  redoDepth,
  selectAll,
  toggleComment,
  undo,
  undoDepth,
} from "@codemirror/commands";
import { cpp } from "@codemirror/lang-cpp";
import { python } from "@codemirror/lang-python";
import {
  HighlightStyle,
  StreamLanguage,
  bracketMatching,
  foldGutter,
  foldKeymap,
  indentOnInput,
  indentRange,
  indentUnit,
  syntaxHighlighting,
  syntaxTree,
} from "@codemirror/language";
import { lintGutter, setDiagnostics, type Diagnostic } from "@codemirror/lint";
import { gotoLine, highlightSelectionMatches, openSearchPanel, search, searchKeymap } from "@codemirror/search";
import { Compartment, EditorState, Prec, type Extension } from "@codemirror/state";
import {
  EditorView,
  crosshairCursor,
  drawSelection,
  dropCursor,
  highlightActiveLine,
  highlightActiveLineGutter,
  highlightSpecialChars,
  hoverTooltip,
  keymap,
  lineNumbers,
  placeholder,
  rectangularSelection,
  type ViewUpdate,
} from "@codemirror/view";
import { tags as t } from "@lezer/highlight";
import type { CodeMessage, PlacedPart } from "../api";
import { LANG_NAMES, effectiveCode, fileName, hint, langOf, langsFor, runsCode, template, type CodeLang } from "../code";
import { cleanCode, languageOf } from "../codefix";
import type { Editor } from "../editor";
import { PIECES, librariesOf, membersOf, wordsOf, type Word } from "./codewords";
import { icons } from "./icons";
import { showContextMenu, type MenuItem } from "./menu";
import { pinsInUse } from "./wiring";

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
const FONT_NORMAL = 14;

// ---------- Suggestions ----------

/** A template of the word lists in the form the editor needs: each place to
 *  fill in gets a number, and places with the same text change together. */
function template2snippet(text: string): string {
  const seen: string[] = [];
  return text.replace(/\$\{([^{}]*)\}/g, (_, name: string) => {
    if (!name) return "${}";
    if (!seen.includes(name)) seen.push(name);
    return `\${${seen.indexOf(name) + 1}:${name}}`;
  });
}

const completion = (w: Word, boost: number): Completion => ({
  label: w.label,
  type: w.type,
  boost,
  info: w.use ? `${w.use}\n${w.info}` : w.info,
  ...(w.snippet ? { apply: snippet(template2snippet(w.snippet)) } : {}),
});

/** Names the student made: variables, functions and labels. */
function ownNames(code: string, except: string): string[] {
  const clean = code.replace(/\/\*[\s\S]*?\*\/|\/\/.*$|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'/gm, " ");
  const count = new Map<string, number>();
  for (const [w] of clean.matchAll(/[A-Za-z_]\w{2,}/g)) count.set(w, (count.get(w) ?? 0) + 1);
  // The word being typed stands in the code once by itself.
  return [...count].filter(([w, n]) => w !== except || n > 1).map(([w]) => w);
}

const inText = (ctx: CompletionContext): boolean => /Comment|String|Char/.test(syntaxTree(ctx.state).resolveInner(ctx.pos, -1).name);

const suggest =
  (lang: CodeLang) =>
  (ctx: CompletionContext): CompletionResult | null => {
    const include = ctx.matchBefore(/#\s*include\s*[<"][\w./]*/);
    if (include) {
      const from = include.from + include.text.search(/[<"]/) + 1;
      return { from, options: librariesOf(lang).map((l) => ({ label: l, type: "class" })), validFor: /^[\w./]*$/ };
    }
    if (inText(ctx)) return null;
    const code = ctx.state.doc.toString();
    const member = ctx.matchBefore(/[A-Za-z_]\w*\.\w*/);
    if (member) {
      const dot = member.text.indexOf(".");
      const words = membersOf(lang, member.text.slice(0, dot), code);
      return words.length ? { from: member.from + dot + 1, options: words.map((w, i) => completion(w, 50 - i)), validFor: /^\w*$/ } : null;
    }
    const word = ctx.matchBefore(/[A-Za-z_]\w*/);
    if (!ctx.explicit && (!word || word.text.length < 2)) return null;
    const words = wordsOf(lang);
    const known = new Set(words.map((w) => w.label));
    const own = ownNames(code, word?.text ?? "").filter((n) => !known.has(n));
    return {
      from: word ? word.from : ctx.pos,
      options: [...words.map((w) => completion(w, w.type === "function" ? 20 : 10)), ...own.map((n) => ({ label: n, type: "variable" }))],
      validFor: /^\w*$/,
    };
  };

/** The word at a place, explained in a small box under the mouse. */
const explain = (lang: CodeLang): Extension =>
  hoverTooltip((view, pos) => {
    const line = view.state.doc.lineAt(pos);
    const at = pos - line.from;
    for (const m of line.text.matchAll(/(?:([A-Za-z_]\w*)\.)?([A-Za-z_]\w*)/g)) {
      const end = m.index + m[0].length;
      const from = end - (m[2]?.length ?? 0);
      if (at < m.index || at > end) continue;
      if (/Comment|String/.test(syntaxTree(view.state).resolveInner(line.from + from + 1, -1).name)) return null;
      const w = (m[1] && at >= from ? membersOf(lang, m[1], view.state.doc.toString()) : wordsOf(lang)).find((q) => q.label === (m[1] && at < from ? m[1] : m[2]));
      if (!w) return null;
      return {
        pos: line.from + from,
        end: line.from + end,
        above: true,
        create: () => {
          const dom = document.createElement("div");
          dom.className = "cm-explain";
          const use = document.createElement("code");
          use.textContent = w.use || w.label;
          const info = document.createElement("span");
          info.textContent = w.info;
          dom.append(use, info);
          return { dom };
        },
      };
    }
    return null;
  });

/** Typing the closing brace that the editor has already put in goes past it,
 *  instead of adding one too many. */
const closingBrace = EditorView.inputHandler.of((view, from, to, text) => {
  if (text !== "}" || from !== to) return false;
  const { doc } = view.state;
  const code = doc.toString();
  const next = /^\s*\}/.exec(code.slice(to, to + 400));
  if (!next) return false;
  const bare = code.replace(/\/\*[\s\S]*?\*\/|\/\/.*$|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'/gm, "");
  if ((bare.match(/\{/g)?.length ?? 0) !== (bare.match(/\}/g)?.length ?? 0)) return false;
  const line = doc.lineAt(from);
  const brace = to + next[0].length - 1;
  // An empty line before the brace is not needed any more.
  const blank = line.text.trim() === "" && doc.lineAt(brace).number > line.number;
  const cut = blank ? { from: line.from, to: doc.lineAt(brace).from } : undefined;
  view.dispatch({
    ...(cut ? { changes: cut } : {}),
    selection: { anchor: brace + 1 - (cut ? cut.to - cut.from : 0) },
    userEvent: "input.type",
    scrollIntoView: true,
  });
  return true;
});

/** The word (or the name of a library) before the cursor. */
const typed = (s: EditorState): string => {
  const line = s.doc.lineAt(s.selection.main.head);
  const before = line.text.slice(0, s.selection.main.head - line.from);
  return ((/^\s*#\s*include\b/.test(before) ? /[\w./]*$/ : /\w*$/).exec(before) ?? [""])[0];
};

/** The word is already there in full, and a line may end with it. */
function isWhole(s: EditorState, c: Completion): boolean {
  const word = typed(s);
  if (c.label !== word) return false;
  if (!c.apply || word === "else") return true;
  return /^\s*(from|import)\b/.test(s.doc.lineAt(s.selection.main.head).text);
}

/** Highlights the first suggestion when it goes on with the word that is being
 *  typed. Others, with the word somewhere in their middle, only stand in the list. */
const highlightFirst = EditorView.updateListener.of((u) => {
  if (completionStatus(u.state) !== "active" || selectedCompletionIndex(u.state) !== null) return;
  const [first] = currentCompletions(u.state);
  const word = typed(u.state).toLowerCase();
  if (first && first.label.toLowerCase().startsWith(word)) u.view.dispatch({ effects: setSelectedCompletion(0) });
});

/** Enter and Tab take the highlighted suggestion. When the word is complete
 *  already, Enter starts a new line as always. */
const takeSuggestion = Prec.highest(
  keymap.of([
    {
      key: "Enter",
      run: (v) => {
        if (completionStatus(v.state) !== "active") return false;
        const chosen = selectedCompletion(v.state);
        if (chosen && !isWhole(v.state, chosen)) return acceptCompletion(v);
        closeCompletion(v);
        return false;
      },
    },
    {
      key: "Tab",
      run: (v) => {
        if (completionStatus(v.state) !== "active") return false;
        if (selectedCompletionIndex(v.state) === null) moveCompletionSelection(true)(v);
        return acceptCompletion(v);
      },
    },
  ]),
);

export interface CodeViewHooks {
  setStatus: (msg: string, warn?: boolean) => void;
  /** Starts or stops the simulation. */
  simulate: () => void;
  /** Builds the changed code and starts again. */
  restart: () => void;
  /** Builds the shown board's code without running it. */
  check: () => void;
  label: (p: PlacedPart) => string;
}

/** A mistake and its place, which moves with the code while it is edited. */
interface Problem {
  m: CodeMessage;
  from: number;
  to: number;
}

export class CodeView {
  private view: EditorView;
  private states = new Map<string, EditorState>();
  private boardId: string | null = null;
  private shownId: string | null = null;
  private readonly langSlot = new Compartment();
  private readonly fontSlot = new Compartment();
  private fontSize = FONT_NORMAL;
  private lastTabs = "";
  private lastPins = "";
  private lastSelected = "";
  /** Errors and warnings of each board's last build. */
  private problems = new Map<string, Problem[]>();
  /** Boards whose code was edited after their last build. */
  private edited = new Set<string>();
  /** The running program is older than the code. */
  private changed = false;
  private noteTimer = 0;
  /** Until then the message about a mistake stays in the status bar. */
  private quietUntil = 0;

  constructor(
    private readonly host: HTMLElement,
    private readonly editor: Editor,
    private readonly hooks: CodeViewHooks,
  ) {
    host.innerHTML = `
      <div class="code-tabs" role="tablist" aria-label="Boards"></div>
      <div class="code-bar">
        <span class="code-file"></span>
        <label class="code-lang"><span>Language</span><select></select></label>
        <span class="spacer"></span>
        <button class="btn small code-insert" type="button" title="Put a ready piece of code at the cursor">Insert ${icons.chevron}</button>
        <button class="btn small code-tidy" type="button" title="Straighten the lines of the code (Ctrl+T)">Tidy</button>
        <button class="btn small code-find" type="button" title="Find and replace (Ctrl+F)">Find</button>
        <button class="btn small code-check" type="button" title="Look for mistakes without running the code (Ctrl+R)">Check</button>
        <button class="btn small code-run" type="button" title="Build the code and start the simulation, or stop it (F5)"><span class="run-start">${icons.simulate}<span>Simulate</span></span><span class="run-stop">${icons.stop}<span>Stop</span></span></button>
      </div>
      <div class="code-hint"><span class="code-pins"></span><span class="code-about"></span></div>
      <div class="code-note" hidden><span></span><button class="btn small" type="button"></button></div>
      <div class="code-editor"></div>
      <div class="code-problems" hidden aria-label="Mistakes in the code"></div>
      <div class="code-empty" hidden>
        <p><b>No board yet</b></p>
        <p>Place a board that runs a program, such as an Arduino Uno: Parts bin, group Boards. Its code appears here.</p>
      </div>`;
    try {
      const size = Number(localStorage.getItem(FONT_KEY));
      if (size >= FONT_MIN && size <= FONT_MAX) this.fontSize = size;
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
    // The buttons leave the keyboard with the code.
    this.$(".code-bar").addEventListener("mousedown", (e) => {
      if ((e.target as Element).closest("button")) e.preventDefault();
    });
    this.$(".code-run").addEventListener("click", () => this.hooks.simulate());
    this.$(".code-check").addEventListener("click", () => this.hooks.check());
    this.$(".code-find").addEventListener("click", () => this.find());
    this.$(".code-tidy").addEventListener("click", () => this.tidy());
    this.$(".code-insert").addEventListener("click", (e) => {
      const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
      showContextMenu(this.pieceItems(), r.left, r.bottom + 2);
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

  private get lang(): CodeLang {
    const b = this.board;
    return b ? langOf(b) : "cpp";
  }

  /** The board whose code is shown. */
  get board(): PlacedPart | undefined {
    return this.boardId ? this.editor.part(this.boardId) : undefined;
  }

  /** Shows the code of this board the next time the view is drawn. */
  select(id: string): void {
    if (id !== this.boardId && runsCode(this.editor.part(id)?.kind ?? "")) {
      this.saveState();
      this.boardId = id;
      this.lastTabs = "";
    }
  }

  focus(): void {
    this.view.focus();
  }

  private saveState(): void {
    if (this.shownId) this.states.set(this.shownId, this.view.state);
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
      highlightSelectionMatches({ wholeWords: true, minSelectionLength: 2 }),
      search({ top: true }),
      placeholder("Type your program here, or paste it."),
      takeSuggestion,
      highlightFirst,
      keymap.of([
        ...closeBracketsKeymap,
        ...completionKeymap,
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
      this.langSlot.of([language(lang), explain(lang), lang === "python" || lang === "asm51" ? [] : closingBrace]),
      autocompletion({ override: [suggest(lang)], selectOnOpen: false, icons: false, maxRenderedOptions: 40 }),
      this.fontSlot.of(this.fontTheme()),
      EditorView.clipboardInputFilter.of((text) => this.repairPaste(text, lang)),
      EditorView.updateListener.of((u) => this.onUpdate(u)),
      EditorView.contentAttributes.of({ spellcheck: "false", autocorrect: "off", autocapitalize: "off", "aria-label": "Code" }),
    ];
  }

  private fontTheme(): Extension {
    return EditorView.theme({ "&": { fontSize: `${this.fontSize}px` } });
  }

  private onUpdate(u: ViewUpdate): void {
    const id = this.shownId;
    if (u.docChanged && id) {
      this.followProblems(u, id);
      this.editor.setCode(id, { code: u.state.doc.toString() });
      window.clearTimeout(this.noteTimer);
      this.noteTimer = window.setTimeout(() => this.showNote(), 400);
    }
    const listChanged = completionStatus(u.startState) !== completionStatus(u.state);
    if (u.selectionSet || u.docChanged || listChanged || (u.focusChanged && performance.now() > this.quietUntil)) this.cursorStatus(u.view);
  }

  private cursorStatus(v: EditorView): void {
    const b = this.board;
    if (!v.hasFocus || !b) return;
    if (completionStatus(v.state) === "active") {
      this.hooks.setStatus("Enter takes the highlighted word, the arrow keys choose another one. Keep typing to go on without it.");
      return;
    }
    const sel = v.state.selection.main;
    const line = v.state.doc.lineAt(sel.head);
    const chosen = sel.empty ? "" : ` · ${sel.to - sel.from} characters selected`;
    this.hooks.setStatus(`Editing the code of ${this.hooks.label(b)} · Line ${line.number}, column ${sel.head - line.from + 1}${chosen}`);
  }

  private stateFor(b: PlacedPart): EditorState {
    const lang = langOf(b);
    const have = this.states.get(b.id);
    const code = effectiveCode(b) ?? "";
    if (have && have.doc.toString() === code) return have;
    return EditorState.create({ doc: code, extensions: this.extensions(lang) });
  }

  // ---------- Mistakes ----------

  /** Shows the errors and warnings of a board's last build (an empty list clears them). */
  setMessages(id: string, list: CodeMessage[]): void {
    this.edited.delete(id);
    if (id === this.shownId) this.problems.set(id, list.map((m) => this.locate(m)));
    else this.problems.set(id, list.map((m) => ({ m, from: -1, to: -1 })));
    if (id === this.shownId) this.showProblems();
  }

  /** Where a message belongs in the shown code: the word at its place, or the whole line. */
  private locate(m: CodeMessage): Problem {
    const doc = this.view.state.doc;
    if (m.line < 1 || m.line > doc.lines) return { m, from: -1, to: -1 };
    const line = doc.line(m.line);
    const lead = /^\s*/.exec(line.text)?.[0].length ?? 0;
    if (m.column < 1) return { m, from: line.from + lead, to: line.to };
    const from = Math.min(line.to, line.from + m.column - 1);
    const word = /^[\w.]+/.exec(doc.sliceString(from, line.to));
    // A sign that is missing at the end of a line has no word: mark the line's end.
    return from >= line.to && line.to > line.from ? { m, from: line.to - 1, to: line.to } : { m, from, to: word ? from + word[0].length : Math.min(line.to, from + 1) };
  }

  /** While the code is edited, the messages move with their lines, and those
   *  of an edited line go: the student is correcting it. */
  private followProblems(u: ViewUpdate, id: string): void {
    const list = this.problems.get(id);
    if (!list?.length) return;
    this.edited.add(id);
    const old = u.startState.doc;
    const touched = (p: Problem): boolean => {
      if (p.from < 0) return false;
      const line = old.lineAt(p.from);
      let hit = false;
      u.changes.iterChangedRanges((a, b) => {
        if (a <= line.to && b >= line.from) hit = true;
      });
      return hit;
    };
    this.problems.set(
      id,
      list.filter((p) => !touched(p)).map((p) => (p.from < 0 ? p : { m: p.m, from: u.changes.mapPos(p.from), to: u.changes.mapPos(p.to) })),
    );
    // Not in the middle of the editor's own update.
    queueMicrotask(() => this.showProblems());
  }

  /** Marks the messages in the code and lists them under the editor. */
  private showProblems(): void {
    const id = this.shownId;
    const { doc } = this.view.state;
    const list = ((id && this.problems.get(id)) || []).map((p) => (p.from < 0 && p.m.line > 0 ? this.locate(p.m) : p));
    if (id) this.problems.set(id, list);
    const marks: Diagnostic[] = list
      .filter((p) => p.from >= 0 && p.to <= doc.length)
      .map((p) => ({ from: p.from, to: Math.max(p.to, p.from), severity: p.m.severity, message: p.m.message }));
    this.view.dispatch(setDiagnostics(this.view.state, marks));
    const box = this.$(".code-problems");
    box.hidden = list.length === 0;
    if (!list.length) {
      box.replaceChildren();
      return;
    }
    const errors = list.filter((p) => p.m.severity === "error").length;
    const count = (n: number, one: string): string => (n ? `${n} ${one}${n === 1 ? "" : "s"}` : "");
    const old = id !== null && this.edited.has(id);
    const head = document.createElement("div");
    head.className = "code-problems-head";
    head.textContent = `${[count(errors, "mistake"), count(list.length - errors, "warning")].filter(Boolean).join(", ")}. ${
      old
        ? "The code has changed since: press Check to look again."
        : errors > 1
          ? "Start with the first one: the others often come from it."
          : errors
            ? "Click it to go to its line."
            : "The program can run."
    }`;
    const rows = list.map((p) => {
      const row = document.createElement("button");
      row.type = "button";
      row.className = `code-problem ${p.m.severity}`;
      const where = p.from >= 0 ? `Line ${doc.lineAt(Math.min(p.from, doc.length)).number}` : "";
      row.innerHTML = `<i aria-hidden="true"></i><b></b><span></span>${p.m.detail ? "<em></em>" : ""}`;
      (row.children[1] as HTMLElement).textContent = where;
      (row.children[2] as HTMLElement).textContent = p.m.message;
      if (p.m.detail) (row.children[3] as HTMLElement).textContent = p.m.detail;
      row.title = p.from >= 0 ? "Click to go to this line" : "";
      row.addEventListener("click", () => this.goTo(p));
      return row;
    });
    box.replaceChildren(head, ...rows);
  }

  private goTo(p: Problem): void {
    if (p.from >= 0) this.view.dispatch({ selection: { anchor: Math.min(p.from, this.view.state.doc.length) }, effects: EditorView.scrollIntoView(p.from, { y: "center" }) });
    this.view.focus();
  }

  /** Puts the cursor on the first mistake of the shown board. */
  showFirstMistake(): void {
    this.quietUntil = performance.now() + 400;
    this.render();
    const list = (this.shownId && this.problems.get(this.shownId)) || [];
    const p = list.find((q) => q.m.severity === "error" && q.from >= 0);
    if (p) this.goTo(p);
    else this.view.focus();
  }

  /** Forgets the editors' undo history (a project was opened or closed). */
  reset(): void {
    this.problems.clear();
    this.edited.clear();
    this.states.clear();
    this.boardId = null;
    this.shownId = null;
    this.lastTabs = "";
    this.lastSelected = "";
    this.changed = false;
  }

  // ---------- Drawing ----------

  /** Draws the view. Cheap when nothing changed, so it can run on every change. */
  render(): void {
    const boards = this.boards();
    this.$(".code-empty").hidden = boards.length > 0;
    for (const sel of [".code-bar", ".code-hint", ".code-editor", ".code-tabs"]) this.$(sel).hidden = boards.length === 0;
    if (!boards.length) {
      this.$(".code-note").hidden = true;
      this.$(".code-problems").hidden = true;
      this.boardId = null;
      this.shownId = null;
      return;
    }
    // A board that is selected on the workspace is shown here. Otherwise the
    // one shown before stays, or the first.
    const sel = this.editor.selection;
    const selected = sel?.type === "part" ? sel.id : "";
    if (selected !== this.lastSelected) {
      this.lastSelected = selected;
      this.select(selected);
    }
    if (!runsCode(this.board?.kind ?? "")) this.boardId = boards[0]?.id ?? null;
    const b = this.board;
    if (!b) return;
    const lang = langOf(b);
    this.drawTabs(boards, b, lang);
    this.drawPins(b, lang);

    // The editor: switch to this board's code, or follow a change made elsewhere.
    if (this.shownId !== b.id || this.view.state.doc.toString() !== (effectiveCode(b) ?? "")) {
      if (this.shownId !== b.id) this.saveState();
      const next = this.stateFor(b);
      this.shownId = b.id;
      this.view.setState(next);
      this.view.dispatch({ effects: this.fontSlot.reconfigure(this.fontTheme()) });
      this.showProblems();
    }
    this.showNote();
  }

  private drawTabs(boards: PlacedPart[], b: PlacedPart, lang: CodeLang): void {
    const key = JSON.stringify([b.id, boards.map((p) => [p.id, this.hooks.label(p), langOf(p)])]);
    if (key === this.lastTabs) return;
    this.lastTabs = key;
    this.$(".code-tabs").replaceChildren(
      ...boards.map((p) => {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = `code-tab${p.id === b.id ? " active" : ""}`;
        btn.setAttribute("role", "tab");
        btn.setAttribute("aria-selected", String(p.id === b.id));
        btn.textContent = this.hooks.label(p);
        btn.title = `${this.hooks.label(p)} · ${LANG_NAMES[langOf(p)]}`;
        const show = (): void => {
          this.select(p.id);
          this.render();
        };
        btn.addEventListener("click", () => {
          show();
          this.view.focus();
        });
        btn.addEventListener("contextmenu", (e) => {
          e.preventDefault();
          e.stopPropagation();
          show();
          showContextMenu(this.tabMenu(p), e.clientX, e.clientY);
        });
        return btn;
      }),
    );
    const select = this.$<HTMLSelectElement>(".code-lang select");
    const langs = langsFor(b.kind);
    select.replaceChildren(...langs.map((l) => new Option(LANG_NAMES[l], l)));
    select.value = lang;
    select.disabled = langs.length < 2;
    this.$(".code-file").textContent = fileName(lang);
    this.$(".code-about").textContent = hint(b, lang);
    this.$<HTMLButtonElement>(".code-tidy").hidden = !this.canTidy;
  }

  /** The pins that are in use on the workspace, above the code. */
  private drawPins(b: PlacedPart, lang: CodeLang): void {
    const uses = pinsInUse(this.editor, b, lang);
    const key = JSON.stringify([b.id, uses]);
    if (key === this.lastPins) return;
    this.lastPins = key;
    const box = this.$(".code-pins");
    box.replaceChildren(
      ...uses.flatMap((u) => {
        const s = document.createElement("span");
        s.className = "pin-use";
        const pin = document.createElement("b");
        pin.textContent = u.pin;
        s.append(pin, ` → ${u.to}`);
        return [s, " "];
      }),
    );
    if (uses.length) box.prepend("In your circuit: ");
    box.title = uses.map((u) => `${u.pin} → ${u.to}`).join("\n");
    box.hidden = !uses.length;
  }

  // ---------- Notes above the code ----------

  /** The running program is older than the code (it was edited since). */
  setChanged(on: boolean): void {
    if (on === this.changed) return;
    this.changed = on;
    this.showNote();
  }

  /** One line above the code, with a button, when the student should know something. */
  private showNote(): void {
    const note = this.$(".code-note");
    const b = this.board;
    const n = b ? this.noteFor(b) : null;
    note.hidden = !n;
    if (!n) return;
    const [text, btn] = [note.children[0] as HTMLElement, note.children[1] as HTMLButtonElement];
    text.textContent = n.text;
    btn.hidden = !n.button;
    btn.textContent = n.button ?? "";
    btn.onclick = () => {
      n.act?.();
      this.showNote();
    };
  }

  private noteFor(b: PlacedPart): { text: string; button?: string; act?: () => void } | null {
    const code = effectiveCode(b);
    if (code === null) return { text: "This board has a program from an older version of VSA Simulator, without its code. It still runs. Type or paste code here to replace it." };
    const lang = langOf(b);
    const name = this.hooks.label(b);
    const looks = languageOf(code);
    if (looks && looks !== lang) {
      if (langsFor(b.kind).includes(looks)) return { text: `This looks like ${LANG_NAMES[looks]}, but the language is set to ${LANG_NAMES[lang]}.`, button: `Use ${LANG_NAMES[looks]}`, act: () => this.setLang(looks) };
      return { text: `This looks like ${LANG_NAMES[looks]}. ${name} runs ${langsFor(b.kind).map((l) => LANG_NAMES[l]).join(" or ")}, so this code cannot work on it.` };
    }
    const clean = cleanCode(code, lang);
    if (clean.changed && clean.text !== code) {
      return {
        text: "This code has curly quotes or hidden characters, as in code copied from a web page or Word. They stop it from working.",
        button: "Repair them",
        act: () => {
          this.replaceAll(clean.text);
          this.hooks.setStatus("The quotes and hidden characters are repaired. Ctrl+Z brings the old code back.");
        },
      };
    }
    if (this.changed) return { text: "The code has changed. The simulation still runs the old program.", button: "Restart", act: () => this.hooks.restart() };
    return null;
  }

  private setLang(lang: CodeLang): void {
    const b = this.board;
    if (!b || langOf(b) === lang) return;
    const before = langOf(b);
    const code = effectiveCode(b);
    // Starting code is swapped for the starting code of the other language.
    const unchanged = code === null || code.trim() === "" || code === template(b, before);
    this.states.delete(b.id);
    this.problems.delete(b.id);
    this.editor.setCode(b.id, unchanged ? { codeLang: lang, code: null } : { codeLang: lang });
    this.lastTabs = "";
    this.shownId = null;
    // Redraw everything: the Serial Monitor becomes the Shell for MicroPython.
    this.editor.notify(false);
    this.hooks.setStatus(`${this.hooks.label(b)} now uses ${LANG_NAMES[lang]}.${unchanged ? "" : " Your code was kept."}`);
  }

  // ---------- Editing ----------

  private run(cmd: (v: EditorView) => boolean): void {
    this.view.focus();
    cmd(this.view);
  }

  undo(): void {
    this.run(undo);
  }

  redo(): void {
    this.run(redo);
  }

  get canUndo(): boolean {
    return undoDepth(this.view.state) > 0;
  }

  get canRedo(): boolean {
    return redoDepth(this.view.state) > 0;
  }

  get hasSelection(): boolean {
    return !this.view.state.selection.main.empty;
  }

  private get selectedText(): string {
    const sel = this.view.state.selection.main;
    return this.view.state.sliceDoc(sel.from, sel.to);
  }

  cut(): void {
    const v = this.view;
    if (!this.hasSelection) return;
    navigator.clipboard
      .writeText(this.selectedText)
      .then(() => {
        v.dispatch(v.state.replaceSelection(""), { userEvent: "delete.cut" });
        v.focus();
      })
      .catch(() => this.hooks.setStatus("Could not cut. Press Ctrl+X instead.", true));
  }

  copy(): void {
    if (this.hasSelection) this.copyText(this.selectedText, "The selected code is");
  }

  paste(): void {
    const v = this.view;
    navigator.clipboard
      .readText()
      .then((text) => {
        v.dispatch(v.state.replaceSelection(this.repairPaste(text, this.lang)), { userEvent: "input.paste", scrollIntoView: true });
        v.focus();
      })
      .catch(() => this.hooks.setStatus("Could not paste here. Click in the code and press Ctrl+V.", true));
  }

  selectAll(): void {
    this.run(selectAll);
  }

  find(): void {
    this.run(openSearchPanel);
  }

  comment(): void {
    this.run(toggleComment);
  }

  private copyText(text: string, what: string): void {
    navigator.clipboard
      .writeText(text)
      .then(() => this.hooks.setStatus(`${what} copied.`))
      .catch(() => this.hooks.setStatus("Could not copy. Select the text and press Ctrl+C.", true));
  }

  /** Pasted code gets normal quotes and spaces, and loses copied line numbers. */
  private repairPaste(text: string, lang: CodeLang): string {
    const clean = cleanCode(text, lang);
    if (clean.changed) {
      // After the editor's own message about the cursor.
      window.setTimeout(() => this.hooks.setStatus("Pasted. Curly quotes, hidden characters or line numbers were taken out of the code."), 0);
    }
    return clean.text;
  }

  private replaceAll(text: string): void {
    const v = this.view;
    v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: text }, userEvent: "input.replace" });
    v.focus();
  }

  /** Assembly keeps its columns: there is nothing to straighten by rule. */
  get canTidy(): boolean {
    return this.lang !== "asm51" && this.board !== undefined;
  }

  /** Straightens the code: the lines in braces move right, spaces at the ends go. */
  tidy(): void {
    if (!this.canTidy) return;
    const v = this.view;
    const before = v.state.doc.toString();
    if (this.lang === "python") {
      // The indents carry the meaning here: only tabs and spaces at the ends change.
      const text = before
        .split("\n")
        .map((l) => l.replace(/^[ \t]+/, (s) => s.replace(/\t/g, "    ")).replace(/[ \t]+$/, ""))
        .join("\n");
      if (text !== before) this.replaceAll(text);
    } else {
      const changes = indentRange(v.state, 0, v.state.doc.length);
      if (!changes.empty) v.dispatch({ changes, userEvent: "input.indent" });
      const ends = [...v.state.doc.toString().matchAll(/[ \t]+$/gm)].map((m) => ({ from: m.index, to: m.index + m[0].length }));
      if (ends.length) v.dispatch({ changes: ends, userEvent: "input.indent" });
    }
    v.focus();
    this.hooks.setStatus(v.state.doc.toString() === before ? "The code is tidy already." : "The code is tidy now. Ctrl+Z brings the old lines back.");
  }

  private zoom(step: number): void {
    this.fontSize = step === 0 ? FONT_NORMAL : Math.min(FONT_MAX, Math.max(FONT_MIN, this.fontSize + step));
    this.view.dispatch({ effects: this.fontSlot.reconfigure(this.fontTheme()) });
    try {
      localStorage.setItem(FONT_KEY, String(this.fontSize));
    } catch {
      // Not kept; the size still applies now.
    }
    this.hooks.setStatus(`Code text size ${this.fontSize} (Ctrl+mouse wheel to change, Ctrl+0 for normal).`);
  }

  // ---------- Menus ----------

  /** Ready pieces of code, put in at the cursor with their places to fill in. */
  private pieceItems(): MenuItem[] {
    return PIECES[this.lang].map(([name, code]) => ({
      label: name,
      action: () => {
        const v = this.view;
        const { from, to } = v.state.selection.main;
        const line = v.state.doc.lineAt(from);
        // On a line with code it goes on a new line below.
        const rest = line.text.trim() !== "" && from === to;
        const at = rest ? line.to : from;
        const indent = /^\s*/.exec(line.text)?.[0] ?? "";
        const text = template2snippet(code.replace(/\n$/, "").split("\n").join(`\n${indent}`));
        v.focus();
        snippet(rest ? `\n${indent}${text}` : text)(v, null, at, rest ? at : to);
        this.hooks.setStatus(`${name}: fill in the marked places; Tab goes to the next one.`);
      },
    }));
  }

  private menuItems(): MenuItem[] {
    const hasSel = (): boolean => this.hasSelection;
    return [
      { label: "Undo", shortcut: "Ctrl+Z", enabled: () => this.canUndo, action: () => this.undo() },
      { label: "Redo", shortcut: "Ctrl+Y", enabled: () => this.canRedo, action: () => this.redo() },
      "-",
      { label: "Cut", shortcut: "Ctrl+X", enabled: hasSel, action: () => this.cut() },
      { label: "Copy", shortcut: "Ctrl+C", enabled: hasSel, action: () => this.copy() },
      { label: "Paste", shortcut: "Ctrl+V", action: () => this.paste() },
      { label: "Select all", shortcut: "Ctrl+A", action: () => this.selectAll() },
      { label: "Copy all the code", action: () => this.copyText(this.view.state.doc.toString(), "All the code is") },
      "-",
      { label: "Insert", submenu: () => this.pieceItems() },
      { label: "Tidy the code", shortcut: "Ctrl+T", enabled: () => this.canTidy, action: () => this.tidy() },
      { label: "Comment / uncomment lines", shortcut: "Ctrl+/", action: () => this.comment() },
      { label: "Move lines right", shortcut: "Tab", action: () => this.run(indentMore) },
      { label: "Move lines left", shortcut: "Shift+Tab", action: () => this.run(indentLess) },
      "-",
      { label: "Find and replace…", shortcut: "Ctrl+F", action: () => this.find() },
      { label: "Go to line…", shortcut: "Ctrl+Alt+G", action: () => this.run(gotoLine) },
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
      { label: document.body.classList.contains("simulating") ? "Stop" : "Simulate", shortcut: "F5", action: () => this.hooks.simulate() },
    ];
  }

  private tabMenu(p: PlacedPart): MenuItem[] {
    const langs = langsFor(p.kind);
    return [
      ...langs.map((l): MenuItem => ({ label: LANG_NAMES[l], checked: () => langOf(p) === l, enabled: () => langs.length > 1, action: () => this.setLang(l) })),
      "-",
      { label: "Copy all the code", action: () => this.copyText(effectiveCode(p) ?? "", "All the code is") },
      {
        label: "Replace with the starting code",
        action: () => {
          // An edit in the editor, so Ctrl+Z brings the student's code back.
          this.replaceAll(template(p, langOf(p)));
          this.hooks.setStatus(`${this.hooks.label(p)}: the starting code is back. Ctrl+Z brings your code back.`);
        },
      },
    ];
  }
}
