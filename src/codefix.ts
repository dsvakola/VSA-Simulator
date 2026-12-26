// Code copied from a web page, a PDF or Word often has curly quotes, hidden
// spaces or line numbers that no compiler understands. This puts the normal
// characters back, and tells which language a piece of code is written in.
import type { CodeLang } from "./code";

const DOUBLE = "“”„‟«»＂";
const SINGLE = "‘’‚‛´`＇";
const SPACE = /[\u00a0\u1680\u2000-\u200a\u202f\u205f\u3000]/;
const HIDDEN = /[\u200b-\u200f\u2028-\u202e\u2060\ufeff\u00ad]/;
const SIGNS: Record<string, string> = { "–": "-", "−": "-", "—": "--", "…": "...", "×": "*", "÷": "/", "≤": "<=", "≥": ">=", "≠": "!=" };
const ENTITIES: Array<[string, string]> = [["&lt;", "<"], ["&gt;", ">"], ["&quot;", '"'], ["&#39;", "'"], ["&nbsp;", " "], ["&amp;", "&"]];

/** Takes away the line numbers of a listing: 1, 2, 3 … at the start of every line. */
function withoutNumbers(text: string): string {
  const lines = text.split("\n");
  const rows = lines.filter((l) => l.trim());
  if (rows.length < 4) return text;
  let next: number | null = null;
  for (const l of rows) {
    const n = /^\s*(\d+)(?:[\s.:|]|$)/.exec(l)?.[1];
    if (n === undefined || (next !== null && Number(n) !== next)) return text;
    next = Number(n) + 1;
  }
  return lines.map((l) => l.replace(/^\s*\d+[.:|]?[ \t]?/, "")).join("\n");
}

/** The code with normal characters, and how many were changed. Texts in
 *  quotes and comments keep what the student wrote. */
export function cleanCode(code: string, lang: CodeLang): { text: string; changed: number } {
  const src = withoutNumbers(code.replace(/\r\n?/g, "\n"));
  let changed = src === code.replace(/\r\n?/g, "\n") ? 0 : 1;
  const line = lang === "python" ? "#" : lang === "asm51" ? ";" : "//";
  const c = lang !== "python" && lang !== "asm51";
  let out = "";
  let i = 0;
  const put = (text: string, length: number): void => {
    out += text;
    i += length;
    changed++;
  };
  /** Copies a text in quotes that has just begun, up to its closing quote. */
  const quoted = (kinds: string, straight: string): void => {
    const end = src.indexOf("\n", i);
    const rest = src.slice(i, end < 0 ? src.length : end);
    let k = 0;
    while (k < rest.length && rest[k] !== straight) k += rest[k] === "\\" ? 2 : 1;
    let curly = -1;
    if (k >= rest.length) for (let j = 0; j < rest.length; j++) if (kinds.includes(rest[j] ?? "")) curly = curly < 0 ? j : curly;
    const at = curly >= 0 ? curly : Math.min(k, rest.length);
    out += rest.slice(0, at);
    i += at;
    if (at >= rest.length) return;
    if (curly >= 0) put(straight, 1);
    else {
      out += straight;
      i++;
    }
  };
  while (i < src.length) {
    const ch = src[i] ?? "";
    if (src.startsWith(line, i) || (c && src.startsWith("/*", i))) {
      const block = src.startsWith("/*", i) && c;
      const end = src.indexOf(block ? "*/" : "\n", i + (block ? 2 : 0));
      const to = end < 0 ? src.length : end + (block ? 2 : 0);
      out += src.slice(i, to);
      i = to;
    } else if (lang === "python" && (src.startsWith('"""', i) || src.startsWith("'''", i))) {
      const end = src.indexOf(src.slice(i, i + 3), i + 3);
      const to = end < 0 ? src.length : end + 3;
      out += src.slice(i, to);
      i = to;
    } else if (ch === '"' || ch === "'") {
      out += ch;
      i++;
      quoted(ch === '"' ? DOUBLE : SINGLE, ch);
    } else if (DOUBLE.includes(ch)) {
      put('"', 1);
      quoted(DOUBLE, '"');
    } else if (SINGLE.includes(ch)) {
      put("'", 1);
      quoted(SINGLE, "'");
    } else if (SPACE.test(ch)) put(" ", 1);
    else if (HIDDEN.test(ch)) put("", 1);
    else if (SIGNS[ch] !== undefined) put(SIGNS[ch] ?? "", 1);
    else if (ch >= "！" && ch <= "～") put(String.fromCharCode(ch.charCodeAt(0) - 0xfee0), 1);
    else {
      const entity = ch === "&" ? ENTITIES.find(([e]) => src.startsWith(e, i)) : undefined;
      if (entity) put(entity[1], entity[0].length);
      else {
        out += ch;
        i++;
      }
    }
  }
  return { text: out, changed };
}

/** The language a piece of code is written in, if that is clear. */
export function languageOf(code: string): CodeLang | null {
  const text = code.replace(/\/\*[\s\S]*?\*\//g, "").replace(/\/\/.*$/gm, "");
  if (/\bvoid\s+(setup|loop)\s*\(/.test(text)) return "cpp";
  if (/^\s*#\s*include\s*<\s*(reg5\d|at89\w*)\.h\s*>/im.test(text) || /^\s*sbit\s+\w+\s*=\s*\w+\s*\^/m.test(text)) return "c51";
  if (/^\s*#\s*include\s*<\s*avr\/io\.h\s*>/m.test(text) && /\bmain\s*\(/.test(text)) return "avrc";
  if (text.includes("{") && text.includes(";")) return null;
  if (/^(from\s+\w+\s+import\s|import\s+\w+)/m.test(text) || /^\s*(while\s+True|def\s+\w+\(.*\))\s*:/m.test(text)) return "python";
  if (/^\s*(\w+:)?\s*(ORG\s+\w+|MOV\s+\S+\s*,|SETB\s+\S+|SJMP\s+\S+|ACALL\s+\w+)/im.test(text)) return "asm51";
  return null;
}
