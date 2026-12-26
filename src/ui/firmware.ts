// The ESP8266 MicroPython firmware is not included with the program: the
// student downloads it from micropython.org once and chooses the file here.
import { errorText, esp8266FirmwareChoose, esp8266FirmwareStatus, openLink } from "../api";
import { icons } from "./icons";

const TESTED = "Firmware added. You can now run MicroPython programs on the ESP8266 NodeMCU.";
const UNTESTED =
  "Firmware added. It is not version 1.24.1, the one VSA Simulator is tested with, so some programs may not behave exactly as on a real board.";

/**
 * Shows the firmware box. Resolves to true once the firmware is present.
 * `missing` words the box for a program that needs the firmware now.
 */
export function showFirmware(missing: boolean, onStatus: (msg: string, warn?: boolean) => void): Promise<boolean> {
  return new Promise((resolve) => {
    let ok = false;
    const d = document.createElement("dialog");
    d.className = "ask firmware";
    d.innerHTML = `<button class="icon-btn about-close" aria-label="Close" type="button">${icons.close}</button>
      <h2>ESP8266 MicroPython firmware</h2>
      <p>${missing ? "This MicroPython program needs the ESP8266 MicroPython firmware. " : ""}The firmware is not included with
      VSA Simulator, because Espressif's licence for the software inside it allows its use on ESP8266 chips only. Add it once:</p>
      <ol>
        <li>Open the micropython.org download page and download the latest <b>ESP8266_GENERIC</b> firmware (<b>.bin</b>).
        Version 1.24.1 is the one VSA Simulator is tested with.</li>
        <li>Choose the downloaded file. VSA Simulator keeps a copy, so you need to do this only once.</li>
      </ol>
      <p class="muted small firmware-state"></p>
      <div class="ask-buttons">
        <button class="btn" data-act="open" type="button">${icons.globe} Open micropython.org</button>
        <button class="btn primary" data-act="choose" type="button">Choose file…</button>
        <button class="btn" data-act="close" type="button">Close</button>
      </div>`;
    const state = d.querySelector<HTMLElement>(".firmware-state");
    const say = (msg: string): void => {
      if (state) state.textContent = msg;
    };
    esp8266FirmwareStatus()
      .then((s) => say(s.present ? (s.tested ? "Added: version 1.24.1." : "Added: another MicroPython version.") : "Not added yet."))
      .catch(() => say(""));
    d.querySelector('[data-act="open"]')?.addEventListener("click", () => {
      openLink("esp8266Firmware").catch((e: unknown) => say(errorText(e)));
    });
    d.querySelector('[data-act="choose"]')?.addEventListener("click", () => {
      esp8266FirmwareChoose()
        .then((s) => {
          if (!s) return;
          ok = true;
          onStatus(s.tested ? TESTED : UNTESTED, !s.tested);
          d.close();
        })
        .catch((e: unknown) => say(errorText(e)));
    });
    d.querySelector('[data-act="close"]')?.addEventListener("click", () => d.close());
    d.querySelector(".about-close")?.addEventListener("click", () => d.close());
    d.addEventListener("close", () => {
      d.remove();
      resolve(ok);
    });
    document.body.appendChild(d);
    d.showModal();
  });
}

/** True if the firmware is there; otherwise asks for it first. */
export async function ensureEsp8266Firmware(onStatus: (msg: string, warn?: boolean) => void): Promise<boolean> {
  try {
    if ((await esp8266FirmwareStatus()).present) return true;
  } catch {
    // Ask anyway.
  }
  return showFirmware(true, onStatus);
}
