/**
 * A small popover with the address of the link under the pointer or keyboard
 * focus. One element lives on `<body>` for the whole app; it does not take
 * pointer events, so it never blocks the link it describes.
 */

const CLASS = 'link-href-popover';
const MARGIN = 8;

/** The address a link points to, or null for no target / a `#` placeholder. */
export function linkHref(link: Element): string | null {
  const href = link.getAttribute('href') ?? link.getAttribute('xlink:href');
  const trimmed = href?.trim();
  if (!trimmed || trimmed === '#') return null;
  return trimmed;
}

function linkOf(target: EventTarget | null): Element | null {
  if (!(target instanceof Element)) return null;
  return target.closest('a[href], a[xlink\\:href]');
}

/** Install the link address popover on `doc`; returns the function that removes it. */
export function installLinkPreview(doc: Document = document): () => void {
  const win = doc.defaultView ?? window;
  const popover = doc.createElement('div');
  popover.className = CLASS;
  popover.setAttribute('role', 'tooltip');
  popover.setAttribute('data-testid', 'link-href-popover');
  popover.hidden = true;
  doc.body.appendChild(popover);

  let current: Element | null = null;

  function hide() {
    current = null;
    popover.hidden = true;
    popover.textContent = '';
  }

  function position(link: Element) {
    const rect = link.getBoundingClientRect();
    const box = popover.getBoundingClientRect();
    const maxLeft = Math.max(MARGIN, win.innerWidth - box.width - MARGIN);
    const left = Math.min(Math.max(MARGIN, rect.left), maxLeft);
    let top = rect.bottom + 6;
    if (top + box.height + MARGIN > win.innerHeight) {
      const above = rect.top - box.height - 6;
      top = above >= MARGIN ? above : Math.max(MARGIN, win.innerHeight - box.height - MARGIN);
    }
    popover.style.left = `${Math.round(left)}px`;
    popover.style.top = `${Math.round(top)}px`;
  }

  function show(link: Element | null) {
    if (!link) {
      hide();
      return;
    }
    const href = linkHref(link);
    if (!href) {
      hide();
      return;
    }
    if (current !== link || popover.textContent !== href) {
      current = link;
      popover.textContent = href;
      popover.hidden = false;
    }
    position(link);
  }

  function onOver(ev: MouseEvent) {
    show(linkOf(ev.target));
  }

  function onOut(ev: MouseEvent) {
    const from = linkOf(ev.target);
    if (!from) return;
    if (linkOf(ev.relatedTarget) === from) return;
    hide();
  }

  function onFocusIn(ev: FocusEvent) {
    show(linkOf(ev.target));
  }

  function onFocusOut(ev: FocusEvent) {
    const from = linkOf(ev.target);
    if (!from) return;
    if (linkOf(ev.relatedTarget) === from) return;
    hide();
  }

  function onKeydown(ev: KeyboardEvent) {
    if (ev.key === 'Escape') hide();
  }

  doc.addEventListener('mouseover', onOver);
  doc.addEventListener('mouseout', onOut);
  doc.addEventListener('focusin', onFocusIn);
  doc.addEventListener('focusout', onFocusOut);
  doc.addEventListener('pointerdown', hide, true);
  doc.addEventListener('scroll', hide, true);
  doc.addEventListener('keydown', onKeydown, true);
  win.addEventListener('blur', hide);

  return () => {
    doc.removeEventListener('mouseover', onOver);
    doc.removeEventListener('mouseout', onOut);
    doc.removeEventListener('focusin', onFocusIn);
    doc.removeEventListener('focusout', onFocusOut);
    doc.removeEventListener('pointerdown', hide, true);
    doc.removeEventListener('scroll', hide, true);
    doc.removeEventListener('keydown', onKeydown, true);
    win.removeEventListener('blur', hide);
    popover.remove();
  };
}
