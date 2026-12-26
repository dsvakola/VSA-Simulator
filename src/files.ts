// The File menu: new, open, examples, save, close and export as picture.
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  clearRecent,
  errorText,
  exampleCatalog,
  exampleOpen,
  exportImage,
  needsEsp8266Firmware,
  openProject,
  openRecent,
  recentFiles,
  saveProject,
  startupProject,
  type ExampleBoard,
  type OpenedProject,
  type RecentFile,
} from "./api";
import type { App } from "./app";
import { newProject } from "./editor";
import { ask, askForm } from "./ui/confirm";
import { showExamples } from "./ui/examples";
import { rasterise } from "./ui/picture";
import { setStatus } from "./ui/shell";

const showError = (e: unknown): void => setStatus(errorText(e), "error");

export class Files {
  /** File > Close was used: the work area is empty until File > New or File > Open. */
  closed = false;
  recent: RecentFile[] = [];
  examples: ExampleBoard[] = [];

  constructor(private readonly app: Omit<App, "files" | "actions">) {
    exampleCatalog()
      .then((list) => (this.examples = list))
      .catch(showError);
    void this.loadRecent();
  }

  /** Asks to save unsaved work. Returns false if the student cancels. */
  async confirmLeave(): Promise<boolean> {
    const { editor } = this.app;
    if (!editor.dirty) return true;
    const a = await ask("Save your changes?", `"${editor.name}" has changes that are not saved yet.`, [
      { id: "save", label: "Save", primary: true },
      { id: "discard", label: "Don't save" },
      { id: "cancel", label: "Cancel" },
    ]);
    if (a === "save") return this.save(false);
    return a === "discard";
  }

  async save(saveAs: boolean): Promise<boolean> {
    if (this.closed) return false;
    const { editor } = this.app;
    try {
      const r = await saveProject(editor.project, saveAs ? null : editor.path);
      if (!r) return false;
      editor.markSaved(r[0], r[1]);
      setStatus(`Saved to ${r[0]}`);
      void this.loadRecent();
      return true;
    } catch (e) {
      showError(e);
      return false;
    }
  }

  /** Puts a project on the workspace. */
  private show(r: Pick<OpenedProject, "project" | "name">, path: string | null, message: string): void {
    const { editor, sim, serial, workspace } = this.app;
    sim.stop();
    this.setClosed(false);
    editor.load(r.project, path, r.name);
    serial.reset();
    setStatus(message);
    requestAnimationFrame(() => workspace.fit());
  }

  /** Opens a project; without a path the student picks the file. */
  async open(path?: string): Promise<void> {
    if (!(await this.confirmLeave())) return;
    try {
      const r = path ? await openRecent(path) : await openProject();
      if (r) this.show(r, r.path, `Opened ${r.path}`);
    } catch (e) {
      showError(e);
    }
    void this.loadRecent();
  }

  /** The program was started by double-clicking a project file: opens it. */
  async openStartup(): Promise<void> {
    try {
      const r = await startupProject();
      if (!r) return;
      this.show(r, r.path, `Opened ${r.path}`);
      void this.loadRecent();
    } catch (e) {
      showError(e);
    }
  }

  /** Opens a ready-made circuit with its program, as a new unsaved project. */
  async openExample(board: string, id: string): Promise<void> {
    if (!(await this.confirmLeave())) return;
    try {
      const r = await exampleOpen(board, id);
      this.show(r, null, `Opened example ${r.name}. Press Simulate (F5), or open the Code tab to read and change its code.`);
      if (needsEsp8266Firmware(r.project)) await this.app.sim.askFirmware();
    } catch (e) {
      showError(e);
    }
  }

  /** File > Examples > All examples: a window to look for one. */
  browseExamples(): void {
    showExamples(this.examples, (board, id) => void this.openExample(board, id));
  }

  /** File > New, and File > Close (`closing`), which leaves the work area empty. */
  async fresh(closing = false): Promise<void> {
    if (!(await this.confirmLeave())) return;
    this.show({ project: this.blank(), name: "Untitled" }, null, closing ? "Project closed. Use File > New or File > Open to start again." : "New project.");
    this.setClosed(closing);
    this.app.editor.notify(false);
  }

  blank(): ReturnType<typeof newProject> {
    return newProject(this.app.prefs.value.breadboard);
  }

  /** File > Exit: the window asks to save first. */
  exit(): void {
    getCurrentWindow().close().catch(showError);
  }

  private setClosed(on: boolean): void {
    this.closed = on;
    document.body.classList.toggle("no-project", on);
  }

  private async loadRecent(): Promise<void> {
    this.recent = await recentFiles().catch(() => []);
  }

  clearRecent(): void {
    this.recent = [];
    clearRecent().catch(showError);
  }

  async exportPicture(): Promise<void> {
    const { prefs, workspace, editor } = this.app;
    const f = await askForm(
      "Export as picture",
      [
        {
          id: "format",
          label: "Format",
          type: "select",
          value: prefs.value.exportFormat,
          options: [
            ["png", "PNG, see-through background"],
            ["jpg", "JPG, white background"],
          ],
        },
        {
          id: "dpi",
          label: "Resolution",
          type: "select",
          value: String(prefs.value.exportDpi),
          options: [
            ["300", "300 dpi"],
            ["400", "400 dpi"],
            ["500", "500 dpi"],
            ["600", "600 dpi (sharpest)"],
          ],
          hint: "Dots per inch. Higher is sharper when printed, and makes a bigger file.",
        },
      ],
      "Export…",
    );
    if (!f) return;
    const format = f.format === "jpg" ? "jpg" : "png";
    const dpi = Math.min(600, Math.max(300, Number(f.dpi) || 300));
    prefs.update({ exportFormat: format, exportDpi: dpi });
    const pic = workspace.exportSvg("VSA Simulator");
    if (!pic) {
      setStatus("There is nothing to export yet.", "warn");
      return;
    }
    setStatus("Making the picture…");
    try {
      const bytes = await rasterise(pic.svg, pic.width, pic.height, dpi, format);
      const path = await exportImage(bytes, format, editor.name);
      setStatus(path ? `Picture saved to ${path}` : "Export cancelled.");
    } catch (e) {
      showError(e);
    }
  }
}
