// Brings a piece of the page up to date with new HTML and touches only what
// differs, so a slider keeps moving and a box keeps its cursor while the
// values around it change.

function same(a: Node, b: Node): boolean {
  if (a.nodeType !== b.nodeType || a.nodeName !== b.nodeName) return false;
  return !(a instanceof Element && b instanceof Element) || a.id === b.id;
}

function patch(old: Node, now: Node): void {
  if (!(old instanceof Element) || !(now instanceof Element)) {
    if (old.nodeValue !== now.nodeValue) old.nodeValue = now.nodeValue;
    return;
  }
  for (const { name } of [...old.attributes]) if (!now.hasAttribute(name)) old.removeAttribute(name);
  for (const { name, value } of [...now.attributes]) if (old.getAttribute(name) !== value) old.setAttribute(name, value);
  children(old, now);
  if (old instanceof HTMLInputElement && old !== document.activeElement) old.value = now.getAttribute("value") ?? "";
  if (old instanceof HTMLSelectElement && now instanceof HTMLSelectElement) old.value = now.value;
}

function children(old: Element, now: Element): void {
  const a = [...old.childNodes];
  const b = [...now.childNodes];
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    const was = a[i];
    const is = b[i];
    if (!is) was?.remove();
    else if (!was) old.appendChild(is);
    else if (same(was, is)) patch(was, is);
    else was.replaceWith(is);
  }
}

export function morph(host: Element, html: string): void {
  const t = document.createElement("template");
  t.innerHTML = html;
  const box = document.createElement("div");
  box.appendChild(t.content);
  children(host, box);
}
