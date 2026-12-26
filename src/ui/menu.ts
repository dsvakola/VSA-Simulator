// Menu bar (File, Edit, Part, ...) and right-click menus.
// Menus are rebuilt each time they open, so ticks and greyed items are current.

export type MenuItem =
  | "-"
  | {
      label: string;
      shortcut?: string;
      action?: () => void;
      enabled?: () => boolean;
      checked?: () => boolean;
      /** Colour dot shown before the label (wire colours). */
      color?: string;
      submenu?: () => MenuItem[];
    };

export interface MenuDef {
  label: string;
  items: () => MenuItem[];
}

/** The space kept free between a menu and the edges of the window. */
const GAP = 4;

let openPopup: HTMLElement | null = null;
let onClosed: (() => void) | null = null;
/** What had the keyboard before the menu opened. */
let before: Element | null = null;
/** Opens and closes the submenu of an item. */
const submenus = new WeakMap<Element, { show: () => void; hide: () => void }>();

export function closeMenus(): void {
  if (!openPopup) return;
  const had = document.activeElement;
  const inMenu = openPopup.contains(had) || had?.classList.contains("menubar-item");
  openPopup.remove();
  openPopup = null;
  const cb = onClosed;
  onClosed = null;
  cb?.();
  if (inMenu && before instanceof HTMLElement && before.isConnected) before.focus();
}

function buildList(items: MenuItem[], close: () => void): HTMLElement {
  const list = document.createElement("div");
  list.className = "menu-popup";
  list.setAttribute("role", "menu");
  for (const item of items) {
    if (item === "-") {
      const sep = document.createElement("div");
      sep.className = "menu-sep";
      list.appendChild(sep);
      continue;
    }
    const b = document.createElement("button");
    b.className = "menu-item";
    b.setAttribute("role", "menuitem");
    const enabled = item.enabled ? item.enabled() : true;
    b.disabled = !enabled;
    const tick = item.checked?.() ? "✓" : "";
    const dot = item.color ? `<i class="menu-dot" style="--c:${item.color}"></i>` : "";
    b.innerHTML = `<span class="menu-tick">${tick}</span>${dot}<span class="menu-label"></span><span class="menu-key"></span>${item.submenu ? '<span class="menu-more">›</span>' : ""}`;
    const label = b.querySelector(".menu-label");
    if (label) label.textContent = item.label;
    const keyNode = b.querySelector(".menu-key");
    if (keyNode) keyNode.textContent = item.shortcut ?? "";
    if (item.submenu) {
      const sub = item.submenu;
      let child: HTMLElement | null = null;
      const hide = (): void => {
        child?.remove();
        child = null;
        b.classList.remove("open");
      };
      const show = (): void => {
        if (child || !enabled) return;
        for (const other of list.querySelectorAll(":scope > .menu-item.open")) submenus.get(other)?.hide();
        child = buildList(sub(), close);
        child.classList.add("sub");
        b.classList.add("open");
        b.appendChild(child);
        putBeside(child, b);
      };
      submenus.set(b, { show, hide });
      b.setAttribute("aria-haspopup", "menu");
      b.addEventListener("pointerenter", show);
      b.addEventListener("click", (e) => {
        e.stopPropagation();
        show();
      });
      b.addEventListener("pointerleave", (e) => {
        if (child && !child.contains(e.relatedTarget as Node)) hide();
      });
    } else {
      b.addEventListener("click", (e) => {
        e.stopPropagation();
        close();
        item.action?.();
      });
    }
    list.appendChild(b);
  }
  return list;
}

/** Puts an open list at (x, y), or as near to it as the window allows. */
function putAt(list: HTMLElement, x: number, y: number): void {
  const r = list.getBoundingClientRect();
  list.style.left = `${Math.max(GAP, Math.min(x, window.innerWidth - r.width - GAP))}px`;
  list.style.top = `${Math.max(GAP, Math.min(y, window.innerHeight - r.height - GAP))}px`;
}

/** Puts a submenu beside its item. Without room at the right or at the left it
 *  goes over the list it belongs to, whose left edge stays free, so the
 *  pointer can still go down that list. */
function putBeside(sub: HTMLElement, item: HTMLElement): void {
  const own = item.closest(".menu-popup")?.getBoundingClientRect();
  if (!own) return;
  const { width } = sub.getBoundingClientRect();
  const room = window.innerWidth - GAP;
  let x = own.right - 5;
  if (x + width > room) x = own.left - width + 5;
  if (x < GAP) {
    x = Math.max(room - width, own.left + 44);
    sub.style.maxWidth = `${room - x}px`;
  }
  putAt(sub, x, item.getBoundingClientRect().top - 5);
}

/** Puts a new list in the window and makes it the open menu. */
function openAt(list: HTMLElement, x: number, y: number): void {
  before = document.activeElement;
  document.body.appendChild(list);
  openPopup = list;
  putAt(list, x, y);
}

/** Shows a menu at a screen position (right-click). */
export function showContextMenu(items: MenuItem[], x: number, y: number): void {
  closeMenus();
  const list = buildList(items, closeMenus);
  list.classList.add("context");
  openAt(list, x, y);
}

/** Builds the menu bar into `host`. */
export function buildMenuBar(host: HTMLElement, menus: MenuDef[]): void {
  host.setAttribute("role", "menubar");
  const buttons: HTMLButtonElement[] = [];
  const open = (i: number): void => {
    closeMenus();
    const b = buttons[i];
    const m = menus[i];
    if (!b || !m) return;
    b.classList.add("open");
    const list = buildList(m.items(), closeMenus);
    const r = b.getBoundingClientRect();
    // The menu bar stays free, also in a low window.
    list.style.maxHeight = `${window.innerHeight - r.bottom - GAP}px`;
    openAt(list, r.left, r.bottom);
    onClosed = () => b.classList.remove("open");
  };
  /** From the arrow keys: the menu at the left or right of the open one. */
  stepBar = (by) => {
    const i = buttons.findIndex((b) => b.classList.contains("open"));
    if (i < 0) return;
    open((i + by + buttons.length) % buttons.length);
    focusItem(openPopup, 1);
  };
  menus.forEach((m, i) => {
    const b = document.createElement("button");
    b.className = "menubar-item";
    b.textContent = m.label;
    b.addEventListener("pointerdown", (e) => {
      e.stopPropagation();
      if (b.classList.contains("open")) closeMenus();
      else open(i);
    });
    b.addEventListener("pointerenter", () => {
      if (openPopup && !b.classList.contains("open") && buttons.some((o) => o.classList.contains("open"))) open(i);
    });
    buttons.push(b);
    host.appendChild(b);
  });
}

// ---------- The keyboard in an open menu ----------

let stepBar: ((by: number) => void) | null = null;

/** Gives the keyboard to the next item of a list, from the one that has it. */
function focusItem(list: HTMLElement | null | undefined, by: 1 | -1): void {
  const items = [...(list?.querySelectorAll<HTMLButtonElement>(":scope > .menu-item:not(:disabled)") ?? [])];
  const i = items.findIndex((b) => b === document.activeElement);
  items[i < 0 ? (by > 0 ? 0 : items.length - 1) : (i + by + items.length) % items.length]?.focus();
}

/** The arrow keys walk through the open menu. True if the key was used. */
function walk(key: string): boolean {
  const at = document.activeElement?.closest<HTMLElement>(".menu-item");
  const item = at && openPopup?.contains(at) ? at : null;
  const list = item?.closest<HTMLElement>(".menu-popup") ?? openPopup;
  if (key === "ArrowDown") focusItem(list, 1);
  else if (key === "ArrowUp") focusItem(list, -1);
  else if ((key === "ArrowRight" || key === "Enter" || key === " ") && item && submenus.has(item)) {
    submenus.get(item)?.show();
    focusItem(item.querySelector<HTMLElement>(":scope > .menu-popup"), 1);
  } else if (key === "ArrowLeft" && list !== openPopup) {
    const owner = list?.parentElement;
    owner?.focus();
    if (owner) submenus.get(owner)?.hide();
  } else if (key === "ArrowRight") stepBar?.(1);
  else if (key === "ArrowLeft") stepBar?.(-1);
  else return false;
  return true;
}

// Close on any click outside, on Esc, and when the window loses focus.
// Capture phase, so a right-click can close the old menu before opening a new one.
document.addEventListener(
  "pointerdown",
  (e) => {
    const t = e.target as Element;
    if (openPopup && !openPopup.contains(t) && !t.closest?.(".menubar-item")) closeMenus();
  },
  true,
);
document.addEventListener(
  "keydown",
  (e) => {
    if (!openPopup) return;
    if (e.key === "Escape") closeMenus();
    else if (!walk(e.key)) return;
    e.stopPropagation();
    e.preventDefault();
  },
  true,
);
window.addEventListener("blur", () => closeMenus());
window.addEventListener("resize", () => closeMenus());

/** True while a menu is open (keyboard shortcuts wait). */
export const menuOpen = (): boolean => openPopup !== null;
