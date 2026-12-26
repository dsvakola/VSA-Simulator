// Shared SVG gradients used by every part drawing. They live in one hidden
// SVG in the page, so the workspace and the palette icons can both use them.

const GRADIENTS = `
<linearGradient id="g-silver" x1="0" y1="0" x2="0" y2="1">
  <stop offset="0" stop-color="#dfe2e4"/><stop offset="1" stop-color="#bdc2c6"/>
</linearGradient>
<linearGradient id="g-black" x1="0" y1="0" x2="0" y2="1">
  <stop offset="0" stop-color="#393c3f"/><stop offset="0.14" stop-color="#2b2d30"/><stop offset="1" stop-color="#232527"/>
</linearGradient>
<linearGradient id="g-gloss" x1="0" y1="0" x2="0" y2="1">
  <stop offset="0" stop-color="#ffffff" stop-opacity="0.35"/><stop offset="0.22" stop-color="#ffffff" stop-opacity="0.1"/>
  <stop offset="0.75" stop-color="#000000" stop-opacity="0"/><stop offset="1" stop-color="#000000" stop-opacity="0.18"/>
</linearGradient>
<linearGradient id="g-shade-v" x1="0" y1="0" x2="0" y2="1">
  <stop offset="0" stop-color="#ffffff" stop-opacity="0.14"/><stop offset="0.5" stop-color="#ffffff" stop-opacity="0"/>
  <stop offset="1" stop-color="#000000" stop-opacity="0.12"/>
</linearGradient>
<radialGradient id="g-dome" cx="0.35" cy="0.3" r="0.75">
  <stop offset="0" stop-color="#ffffff" stop-opacity="0.7"/><stop offset="0.35" stop-color="#ffffff" stop-opacity="0.1"/>
  <stop offset="1" stop-color="#000000" stop-opacity="0.2"/>
</radialGradient>
<linearGradient id="g-uno" x1="0" y1="0" x2="0" y2="1">
  <stop offset="0" stop-color="#1e8297"/><stop offset="1" stop-color="#1b788c"/>
</linearGradient>
<linearGradient id="g-lcd-screen" x1="0" y1="0" x2="0" y2="1">
  <stop offset="0" stop-color="#3a68d8"/><stop offset="1" stop-color="#2f58c4"/>
</linearGradient>
<linearGradient id="g-gold" x1="0" y1="0" x2="1" y2="1">
  <stop offset="0" stop-color="#e9c768"/><stop offset="1" stop-color="#c79c39"/>
</linearGradient>
<linearGradient id="g-rainbow" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#e8262b"/><stop offset="0.5" stop-color="#22b14c"/><stop offset="1" stop-color="#1f6fe0"/></linearGradient>
<filter id="f-glow" x="-100%" y="-100%" width="300%" height="300%"><feGaussianBlur stdDeviation="3"/></filter>
<filter id="f-glow-sm" x="-100%" y="-100%" width="300%" height="300%"><feGaussianBlur stdDeviation="0.8" result="b"/><feMerge><feMergeNode in="b"/><feMergeNode in="SourceGraphic"/></feMerge></filter>`;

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
