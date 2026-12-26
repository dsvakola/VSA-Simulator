// What the pins of a board are joined to on the workspace, in words, for the
// line above the code: "13 → Resistor 1 → LED 1".
import type { PlacedPart } from "../api";
import type { CodeLang } from "../code";
import type { Editor } from "../editor";
import { pinPolarity } from "./wires";

/** The GPIO number behind each name printed on the NodeMCU board. */
const NODEMCU: Record<string, string> = { D0: "16", D1: "5", D2: "4", D3: "0", D4: "2", D5: "14", D6: "12", D7: "13", D8: "15", RX: "3", TX: "1" };

/** How a pin is written in the code. */
function inCode(kind: string, lang: CodeLang, pin: string): string {
  const name = pin.replace(/\.\d+$/, (s) => (/^P\d$/.test(pin.slice(0, -s.length)) ? s : ""));
  if (kind === "esp8266-nodemcu") return NODEMCU[name] ? `${NODEMCU[name]} (${name})` : name;
  if (kind === "pico-w") return name.replace(/^GP/, "");
  if (kind.startsWith("arduino") || kind === "esp32-devkit") return name.replace(/^D(?=\d)/, "");
  return lang === "c51" ? name.replace(/^(P\d)\.(\d)$/, "$1^$2") : name;
}

export interface PinUse {
  pin: string;
  to: string;
}

/** The pins of a board that are in use, except the power pins. */
export function pinsInUse(editor: Editor, board: PlacedPart, lang: CodeLang): PinUse[] {
  const nets = editor.connections?.nets ?? [];
  const def = editor.defs.get(board.kind);
  if (!def) return [];
  const split = (k: string): [string, string] => [k.slice(0, k.lastIndexOf(":")), k.slice(k.lastIndexOf(":") + 1)];
  const netOf = (part: string, pin: string): string[] => nets.find((n) => n.pins.includes(`${part}:${pin}`))?.pins ?? [];
  const uses: PinUse[] = [];
  for (const pin of def.pins) {
    if (pinPolarity(pin.name) || /^(RST|RESET|AREF|IOREF|EN|RUN|XTAL\d|EA|ALE|PSEN|NC|3V3_EN|ADC_VREF)/.test(pin.name)) continue;
    const names = new Set<string>();
    for (const k of netOf(board.id, pin.name)) {
      const [id, other] = split(k);
      const p = editor.part(id);
      if (!p || id === board.id) continue;
      let text = editor.label(p);
      if (p.kind === "resistor") {
        // Look behind the resistor: that is what the pin works.
        const far = netOf(id, other === "1" ? "2" : "1").flatMap((q) => {
          const [fid, fpin] = split(q);
          const f = fid !== id && fid !== board.id ? editor.part(fid) : undefined;
          return f && !pinPolarity(fpin) && editor.defs.get(f.kind)?.category !== "power" ? [editor.label(f)] : [];
        });
        if (far.length) text += ` → ${[...new Set(far)].join(", ")}`;
      }
      names.add(text);
    }
    if (names.size) uses.push({ pin: inCode(board.kind, lang, pin.name), to: [...names].join(", ") });
  }
  return uses;
}
