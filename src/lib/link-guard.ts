/**
 * The last line of defence for links: nothing a person clicks may load a web
 * page in place of the app. The preview, the agent chat and the canvas handle
 * their own links; this catches every link they do not (a table drawn in the
 * Write mode, a middle click, a view added later).
 *
 * An external link (`http`, `https`, `mailto`, `tel` or `tg`) opens in the
 * system's default handler. In the Write mode a plain click only places the
 * caret, so there it takes Ctrl/Cmd or the middle button, as the Cerbo links
 * of the editor do.
 */
import { openUrl } from '@tauri-apps/plugin-opener';

const EXTERNAL = /^(https?|mailto|tel|tg):/i;

/** Whether `href` leaves the app: a web, mail, phone or other system-scheme address. */
export function isWebLink(href: string | null | undefined): boolean {
  return !!href && EXTERNAL.test(href.trim());
}

function onLinkClick(ev: MouseEvent) {
  // `auxclick` also fires for the right button, which only opens a menu.
  if (ev.type === 'auxclick' && ev.button !== 1) return;
  const link = (ev.target as Element | null)?.closest?.('a');
  if (!link) return;
  // Handled by the view the link is in.
  if (ev.defaultPrevented) return;
  ev.preventDefault();

  const href = link.getAttribute('href') ?? link.getAttribute('xlink:href');
  if (!href || !isWebLink(href)) return;
  const deliberate = ev.button === 1 || ev.ctrlKey || ev.metaKey;
  if (link.closest('.cm-editor') && !deliberate) return;
  openUrl(href.trim()).catch((e) => console.error('Failed to open external URL:', e));
}

/** Guard every link of `doc`; returns the function that removes the guard. */
export function installLinkGuard(doc: Document = document): () => void {
  doc.addEventListener('click', onLinkClick);
  doc.addEventListener('auxclick', onLinkClick);
  return () => {
    doc.removeEventListener('click', onLinkClick);
    doc.removeEventListener('auxclick', onLinkClick);
  };
}
