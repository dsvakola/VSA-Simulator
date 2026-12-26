// The parts of the program that work together.
import type { Actions } from "./actions";
import type { Editor } from "./editor";
import type { Files } from "./files";
import type { Preferences } from "./prefs";
import type { Simulation } from "./simulation";
import type { CodeView } from "./ui/codeview";
import type { Layout } from "./ui/layout";
import type { PartsBin } from "./ui/palette";
import type { SerialMonitor } from "./ui/serial";
import type { Workspace } from "./ui/workspace";

export interface App {
  editor: Editor;
  workspace: Workspace;
  layout: Layout;
  bin: PartsBin;
  codeView: CodeView;
  serial: SerialMonitor;
  sim: Simulation;
  prefs: Preferences;
  files: Files;
  actions: Actions;
}
