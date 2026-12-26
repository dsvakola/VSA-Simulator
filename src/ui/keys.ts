// The keyboard. Keys that make a web page reload, print or go back must not
// do that here: a student would lose the circuit.

/** True for keys the web view would act on by itself. */
function isBrowserKey(e: KeyboardEvent, k: string): boolean {
  if (e.ctrlKey || e.metaKey) return "rpfgjuhdntowseqkl0123456789+-=".includes(k) || k === "f5" || k === "f4";
  if (e.altKey) return k === "arrowleft" || k === "arrowright" || k === "home";
  return /^(f3|f5|f6|f7|f10|f12|browser.*)$/.test(k);
}

/** One key press, already sorted out. */
export interface Key {
  /** The key in small letters, with its modifiers: "ctrl+shift+r". */
  name: string;
  event: KeyboardEvent;
  /** The student types in a text box or a list. */
  typing: boolean;
  /** The student types in the code editor. */
  inCode: boolean;
}

/** The key without what Shift makes of a digit: Ctrl+Shift+0 is ")" on many keyboards. */
function keyOf(e: KeyboardEvent): string {
  const digit = (e.ctrlKey || e.metaKey) && /^(?:Digit|Numpad)(\d)$/.exec(e.code);
  return digit ? (digit[1] ?? "") : e.key.toLowerCase();
}

/** Calls `act` for each key press that no menu, dialog or editor has used.
 *  `act` returns true if it did something with the key. */
export function watchKeys(act: (k: Key) => boolean, busy: () => boolean): void {
  document.addEventListener("keydown", (event) => {
    if (event.defaultPrevented) return;
    const k = keyOf(event);
    if (["control", "shift", "alt", "meta"].includes(k)) return;
    const t = event.target instanceof Element ? event.target : document.body;
    const name = `${event.ctrlKey || event.metaKey ? "ctrl+" : ""}${event.altKey ? "alt+" : ""}${event.shiftKey && k !== "|" && k !== "+" ? "shift+" : ""}${k === " " ? "space" : k}`;
    const typing = t.matches("input, select, textarea");
    const done = !busy() && act({ name, event, typing, inCode: t.closest(".cm-editor") !== null });
    if (done || isBrowserKey(event, k)) event.preventDefault();
  });
}
