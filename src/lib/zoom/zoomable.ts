/**
 * Delegated click on a rendered surface (the page preview, an agent message):
 * a picture or a drawn mermaid diagram opens in the fullscreen viewer. One
 * listener on the root, so it survives the surface replacing its HTML.
 */
import { MERMAID_CLASS } from '../mermaid-plugin';
import { openZoom, type ZoomContent } from './zoom-store.svelte';

/** The class a surface gets, so its pictures and diagrams show a zoom cursor. */
export const ZOOMABLE_CLASS = 'zoomable-surface';

/** The size of a drawn SVG: its `viewBox`, else its box on screen. */
export function svgSize(svg: SVGSVGElement): { w: number; h: number } {
  const vb = svg.getAttribute('viewBox')?.trim().split(/[\s,]+/).map(Number);
  if (vb && vb.length === 4 && vb[2] > 0 && vb[3] > 0) return { w: vb[2], h: vb[3] };
  const r = svg.getBoundingClientRect();
  return { w: r.width || 300, h: r.height || 150 };
}

/** What a click on `target` opens, or null when it is not a zoomable thing. */
export function zoomTarget(target: EventTarget | null, root: Element): ZoomContent | null {
  if (!(target instanceof Element) || !root.contains(target)) return null;
  const img = target.closest('img');
  if (img && root.contains(img)) {
    // A linked picture follows its link.
    if (img.closest('a')) return null;
    const src = img.currentSrc || img.getAttribute('src');
    if (!src) return null;
    return { kind: 'image', src, alt: img.alt };
  }
  const diagram = target.closest<HTMLElement>(`.${MERMAID_CLASS}`);
  if (!diagram || !root.contains(diagram) || diagram.hasAttribute('data-mermaid-error')) return null;
  const svg = diagram.querySelector<SVGSVGElement>(':scope > svg');
  if (!svg) return null;
  // A click on a link inside the diagram stays a link.
  if (target.closest('a')) return null;
  const { w, h } = svgSize(svg);
  return { kind: 'svg', markup: svg.outerHTML, w, h, alt: svg.getAttribute('aria-roledescription') ?? 'Diagram' };
}

/** Svelte action: clicks on pictures and diagrams in `node` open the viewer. */
export function zoomable(node: HTMLElement) {
  node.classList.add(ZOOMABLE_CLASS);
  const onClick = (e: MouseEvent) => {
    if (e.button !== 0 || e.defaultPrevented) return;
    // A selection drag that ends on a picture is not a click on it.
    if (window.getSelection()?.toString()) return;
    const content = zoomTarget(e.target, node);
    if (!content) return;
    e.preventDefault();
    e.stopPropagation();
    openZoom(content);
  };
  node.addEventListener('click', onClick);
  return {
    destroy() {
      node.removeEventListener('click', onClick);
      node.classList.remove(ZOOMABLE_CLASS);
    },
  };
}
