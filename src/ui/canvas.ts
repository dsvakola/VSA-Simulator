// The workspace: an SVG canvas with zoom and pan that shows the breadboard.
// Hovering a hole lights up every hole joined to it inside the breadboard.
import type { BreadboardLayout, Hole } from "../api";

const SVG_NS = "http://www.w3.org/2000/svg";
const MIN_ZOOM = 0.5;
const MAX_ZOOM = 12;

export interface CanvasEvents {
  onHover: (hole: Hole | null, joined: number) => void;
  onZoom: (percent: number) => void;
}

function el<K extends keyof SVGElementTagNameMap>(tag: K, attrs: Record<string, string | number>): SVGElementTagNameMap[K] {
  const node = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, String(v));
  return node;
}

export class Workspace {
  private readonly svg: SVGSVGElement;
  private readonly world: SVGGElement;
  private board: BreadboardLayout | null = null;
  private holeNodes: SVGRectElement[] = [];
  private strips: number[][] = [];
  private lit: number[] = [];
  private zoom = 1;
  private panX = 0;
  private panY = 0;
  private drag: { x: number; y: number; panX: number; panY: number } | null = null;

  constructor(host: HTMLElement, private readonly events: CanvasEvents) {
    this.svg = el("svg", { class: "workspace-svg", role: "img", "aria-label": "Breadboard workspace" });
    const defs = el("defs", {});
    const pattern = el("pattern", { id: "grid-dots", width: 20, height: 20, patternUnits: "userSpaceOnUse" });
    pattern.appendChild(el("circle", { cx: 1, cy: 1, r: 1, class: "grid-dot" }));
    defs.appendChild(pattern);
    this.svg.appendChild(defs);
    this.svg.appendChild(el("rect", { width: "100%", height: "100%", fill: "url(#grid-dots)" }));
    this.world = el("g", {});
    this.svg.appendChild(this.world);
    host.appendChild(this.svg);

    this.svg.addEventListener("wheel", (e) => this.onWheel(e), { passive: false });
    this.svg.addEventListener("pointerdown", (e) => this.onPointerDown(e));
    this.svg.addEventListener("pointermove", (e) => this.onPointerMove(e));
    this.svg.addEventListener("pointerup", (e) => this.endDrag(e));
    this.svg.addEventListener("pointercancel", (e) => this.endDrag(e));
    new ResizeObserver(() => this.apply()).observe(host);
  }

  showBreadboard(layout: BreadboardLayout): void {
    this.board = layout;
    this.world.replaceChildren();
    this.holeNodes = [];
    this.lit = [];
    this.strips = Array.from({ length: layout.stripCount }, () => []);

    const g = el("g", { class: "breadboard" });
    g.appendChild(el("rect", { x: 0, y: 0, width: layout.width, height: layout.height, rx: 6, class: "bb-body" }));
    g.appendChild(
      el("rect", {
        x: 4,
        y: layout.channelY,
        width: layout.width - 8,
        height: layout.channelHeight,
        rx: 1.5,
        class: "bb-channel",
      }),
    );
    for (const r of layout.rails) {
      g.appendChild(
        el("line", {
          x1: 14,
          x2: layout.width - 14,
          y1: r.lineY,
          y2: r.lineY,
          class: r.polarity === "positive" ? "bb-rail-pos" : "bb-rail-neg",
        }),
      );
      const sign = r.polarity === "positive" ? "+" : "−";
      for (const x of [8, layout.width - 8]) {
        const t = el("text", { x, y: r.y + 2.6, class: `bb-sign ${r.polarity}` });
        t.textContent = sign;
        g.appendChild(t);
      }
    }
    for (const label of layout.labels) {
      const t = el("text", { x: label.x, y: label.y, class: "bb-label" });
      t.textContent = label.text;
      g.appendChild(t);
    }
    layout.holes.forEach((h, i) => {
      const node = el("rect", { x: h.x - 2.2, y: h.y - 2.2, width: 4.4, height: 4.4, rx: 0.8, class: "bb-hole" });
      node.dataset.index = String(i);
      this.holeNodes.push(node);
      this.strips[h.strip]?.push(i);
      g.appendChild(node);
    });
    g.addEventListener("pointerover", (e) => this.onHoleOver(e));
    g.addEventListener("pointerleave", () => this.clearLit());
    this.world.appendChild(g);
    this.fit();
  }

  zoomBy(factor: number): void {
    const r = this.svg.getBoundingClientRect();
    this.zoomAround(r.width / 2, r.height / 2, factor);
  }

  fit(): void {
    if (!this.board) return;
    const r = this.svg.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) return;
    const pad = 48;
    this.zoom = Math.min((r.width - pad * 2) / this.board.width, (r.height - pad * 2) / this.board.height);
    this.zoom = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, this.zoom));
    this.panX = (r.width - this.board.width * this.zoom) / 2;
    this.panY = (r.height - this.board.height * this.zoom) / 2;
    this.apply();
  }

  private apply(): void {
    this.world.setAttribute("transform", `translate(${this.panX} ${this.panY}) scale(${this.zoom})`);
    this.events.onZoom(Math.round(this.zoom * 100));
  }

  private zoomAround(cx: number, cy: number, factor: number): void {
    const next = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, this.zoom * factor));
    const k = next / this.zoom;
    this.panX = cx - (cx - this.panX) * k;
    this.panY = cy - (cy - this.panY) * k;
    this.zoom = next;
    this.apply();
  }

  private onWheel(e: WheelEvent): void {
    e.preventDefault();
    const r = this.svg.getBoundingClientRect();
    this.zoomAround(e.clientX - r.left, e.clientY - r.top, Math.exp(-e.deltaY * 0.0015));
  }

  private onPointerDown(e: PointerEvent): void {
    // Left button on empty space, or the middle button anywhere, pans the view.
    const onHole = e.target instanceof SVGRectElement && e.target.classList.contains("bb-hole");
    if (e.button === 1 || (e.button === 0 && !onHole)) {
      this.drag = { x: e.clientX, y: e.clientY, panX: this.panX, panY: this.panY };
      this.svg.setPointerCapture(e.pointerId);
      this.svg.classList.add("panning");
    }
  }

  private onPointerMove(e: PointerEvent): void {
    if (!this.drag) return;
    this.panX = this.drag.panX + e.clientX - this.drag.x;
    this.panY = this.drag.panY + e.clientY - this.drag.y;
    this.apply();
  }

  private endDrag(e: PointerEvent): void {
    if (!this.drag) return;
    this.drag = null;
    this.svg.releasePointerCapture(e.pointerId);
    this.svg.classList.remove("panning");
  }

  private onHoleOver(e: PointerEvent): void {
    if (this.drag) return;
    const t = e.target;
    if (!(t instanceof SVGRectElement) || t.dataset.index === undefined) {
      this.clearLit();
      return;
    }
    const hole = this.board?.holes[Number(t.dataset.index)];
    if (!hole) return;
    this.clearLit();
    this.lit = this.strips[hole.strip] ?? [];
    for (const i of this.lit) this.holeNodes[i]?.classList.add("lit");
    t.classList.add("hover");
    this.events.onHover(hole, this.lit.length);
  }

  private clearLit(): void {
    for (const i of this.lit) this.holeNodes[i]?.classList.remove("lit", "hover");
    this.lit = [];
    this.events.onHover(null, 0);
  }
}
