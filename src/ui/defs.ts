// Shared SVG gradients used by every part drawing. They live in one hidden
// SVG in the page, so the workspace and the palette icons can both use them.

const GRADIENTS = `
<linearGradient id="g-hole" x1="0" y1="0" x2="0" y2="1">
  <stop offset="0" stop-color="#b4b4b4"/><stop offset="0.5" stop-color="#bdbdbd"/><stop offset="0.5" stop-color="#e9e9e9"/><stop offset="1" stop-color="#f3f3f3"/>
</linearGradient>
<linearGradient id="g-metal-h" x1="0" y1="0" x2="1" y2="0">
  <stop offset="0" stop-color="#7d8186"/><stop offset="0.45" stop-color="#e9ecef"/><stop offset="1" stop-color="#8a8e93"/>
</linearGradient>
<linearGradient id="g-metal-v" x1="0" y1="0" x2="0" y2="1">
  <stop offset="0" stop-color="#7d8186"/><stop offset="0.45" stop-color="#e9ecef"/><stop offset="1" stop-color="#8a8e93"/>
</linearGradient>
<linearGradient id="g-silver" x1="0" y1="0" x2="0" y2="1">
  <stop offset="0" stop-color="#f4f5f6"/><stop offset="0.5" stop-color="#c9cdd1"/><stop offset="1" stop-color="#9ea3a8"/>
</linearGradient>
<linearGradient id="g-resistor" x1="0" y1="0" x2="0" y2="1">
  <stop offset="0" stop-color="#f6e4bd"/><stop offset="0.35" stop-color="#e2c48e"/><stop offset="1" stop-color="#b48f57"/>
</linearGradient>
<linearGradient id="g-black" x1="0" y1="0" x2="0" y2="1">
  <stop offset="0" stop-color="#555a5f"/><stop offset="0.5" stop-color="#2a2d30"/><stop offset="1" stop-color="#151617"/>
</linearGradient>
<linearGradient id="g-black-h" x1="0" y1="0" x2="1" y2="0">
  <stop offset="0" stop-color="#1b1c1e"/><stop offset="0.45" stop-color="#4b4f53"/><stop offset="1" stop-color="#1b1c1e"/>
</linearGradient>
<linearGradient id="g-gloss" x1="0" y1="0" x2="1" y2="0">
  <stop offset="0" stop-color="#ffffff" stop-opacity="0"/><stop offset="0.25" stop-color="#ffffff" stop-opacity="0.65"/>
  <stop offset="0.45" stop-color="#ffffff" stop-opacity="0.08"/><stop offset="1" stop-color="#000000" stop-opacity="0.18"/>
</linearGradient>
<linearGradient id="g-shade-v" x1="0" y1="0" x2="0" y2="1">
  <stop offset="0" stop-color="#ffffff" stop-opacity="0.35"/><stop offset="0.5" stop-color="#ffffff" stop-opacity="0"/>
  <stop offset="1" stop-color="#000000" stop-opacity="0.25"/>
</linearGradient>
<radialGradient id="g-dome" cx="0.35" cy="0.3" r="0.75">
  <stop offset="0" stop-color="#ffffff" stop-opacity="0.85"/><stop offset="0.25" stop-color="#ffffff" stop-opacity="0.15"/>
  <stop offset="1" stop-color="#000000" stop-opacity="0.25"/>
</radialGradient>
<radialGradient id="g-cap-top" cx="0.4" cy="0.35" r="0.7">
  <stop offset="0" stop-color="#6a6e73"/><stop offset="1" stop-color="#1b1c1e"/>
</radialGradient>
<linearGradient id="g-uno" x1="0" y1="0" x2="0" y2="1">
  <stop offset="0" stop-color="#2a8aa0"/><stop offset="1" stop-color="#1c7488"/>
</linearGradient>
<linearGradient id="g-lcd-screen" x1="0" y1="0" x2="0" y2="1">
  <stop offset="0" stop-color="#3f6fe0"/><stop offset="1" stop-color="#2a50b8"/>
</linearGradient>
<linearGradient id="g-gold" x1="0" y1="0" x2="1" y2="1">
  <stop offset="0" stop-color="#f3d27a"/><stop offset="1" stop-color="#b58b2a"/>
</linearGradient>
<linearGradient id="g-rainbow" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#e8262b"/><stop offset="0.5" stop-color="#22b14c"/><stop offset="1" stop-color="#1f6fe0"/></linearGradient>
<filter id="f-glow" x="-100%" y="-100%" width="300%" height="300%"><feGaussianBlur stdDeviation="3"/></filter>
<filter id="f-glow-sm" x="-100%" y="-100%" width="300%" height="300%"><feGaussianBlur stdDeviation="0.8" result="b"/><feMerge><feMergeNode in="b"/><feMergeNode in="SourceGraphic"/></feMerge></filter>
<linearGradient id="g-ldr" x1="0" y1="0" x2="0" y2="1">
  <stop offset="0" stop-color="#f6d9a0"/><stop offset="1" stop-color="#d9a55a"/>
</linearGradient>`;

/** Adds the shared gradients to the page once. */
export function installDefs(): void {
  if (document.getElementById("vra-defs")) return;
  const holder = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  holder.id = "vra-defs";
  holder.setAttribute("width", "0");
  holder.setAttribute("height", "0");
  holder.setAttribute("aria-hidden", "true");
  holder.style.position = "absolute";
  holder.innerHTML = `<defs>${GRADIENTS}</defs>`;
  document.body.prepend(holder);
}
