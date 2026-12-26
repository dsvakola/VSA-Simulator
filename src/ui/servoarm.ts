// The arm of a servo while a program runs.

/** Where the shaft is in the servo's drawing. */
export const SHAFT = { x: 22, y: 30 };

/** The turn that brings the arm to `deg` (0° points right, 90° up, 180° left). */
export const armTurn = (deg: number): string => `rotate(${(-deg).toFixed(2)} ${SHAFT.x} ${SHAFT.y})`;

/** Longer than the time between two reports of the running program (about
 *  40 ms), so that the arm never waits for the next one. */
const STEP_MS = 60;

/** The simulator says about 25 times a second where the arm is. In between, the
 *  arm goes on with every picture of the screen, so it is seen turning. */
export class ServoArm {
  private from: number;
  private to: number;
  private shown: number;
  private start = 0;
  private frame = 0;

  constructor(
    private readonly horn: Element,
    private readonly angle: Element,
    deg: number,
  ) {
    this.from = this.to = this.shown = deg;
  }

  turnTo(deg: number): void {
    if (deg === this.to) return;
    this.from = this.shown;
    this.to = deg;
    this.start = performance.now();
    if (!this.frame) this.frame = requestAnimationFrame(this.step);
  }

  private readonly step = (now: number): void => {
    const part = Math.min(1, Math.max(0, (now - this.start) / STEP_MS));
    this.shown = this.from + (this.to - this.from) * part;
    this.horn.setAttribute("transform", armTurn(this.shown));
    const text = `${Math.round(this.shown)}°`;
    if (this.angle.textContent !== text) this.angle.textContent = text;
    this.frame = part < 1 && this.horn.isConnected ? requestAnimationFrame(this.step) : 0;
  };
}
