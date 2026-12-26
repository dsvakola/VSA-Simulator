// The student's preferences: kept by Rust, used all over the window.
import { errorText, getPrefs, setPrefs, type BreadboardKind, type Prefs } from "./api";
import { setStatus } from "./ui/shell";

export const BREADBOARDS: Array<[BreadboardKind, string]> = [
  ["full", "Full breadboard (830 points, 63 columns)"],
  ["half", "Half breadboard (400 points, 30 columns)"],
  ["mini", "Mini breadboard (170 points, 17 columns)"],
  ["double", "Double breadboard (two halves joined, for ESP and development boards)"],
  ["doubleFull", "Double full breadboard (two full boards joined, for wide boards)"],
  ["none", "No breadboard (wire parts directly)"],
];

export class Preferences {
  value: Prefs = {
    alignToGrid: true,
    curvyWires: false,
    showGrid: true,
    buzzerSound: true,
    autoWireColors: true,
    startCard: true,
    breadboard: "half",
    exportDpi: 300,
    exportFormat: "png",
  };

  /** `use` puts the preferences to work; it runs after every change. */
  constructor(private readonly use: (p: Prefs) => void) {}

  async load(): Promise<void> {
    try {
      this.value = await getPrefs();
    } catch (e) {
      setStatus(errorText(e), "error");
    }
    this.use(this.value);
  }

  /** Changes some preferences and saves them. */
  update(change: Partial<Prefs>): void {
    this.value = { ...this.value, ...change };
    this.use(this.value);
    setPrefs(this.value)
      .then((p) => (this.value = p))
      .catch((e) => setStatus(errorText(e), "error"));
  }
}
