// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const openUrl = vi.fn(() => Promise.resolve());
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl }));

const { installLinkGuard, isWebLink } = await import('./link-guard');

const YOUTUBE = 'https://www.youtube.com/watch?v=137';

let remove: () => void;
beforeEach(() => {
  openUrl.mockClear();
  remove = installLinkGuard(document);
});
afterEach(() => {
  remove();
  document.body.innerHTML = '';
});

function link(html: string): HTMLElement {
  document.body.innerHTML = html;
  return document.querySelector('a')!;
}

function click(el: Element, type: 'click' | 'auxclick' = 'click', init: MouseEventInit = {}): MouseEvent {
  const ev = new MouseEvent(type, { bubbles: true, cancelable: true, ...init });
  el.dispatchEvent(ev);
  return ev;
}

describe('isWebLink', () => {
  it('knows web and mail addresses', () => {
    expect(isWebLink(YOUTUBE)).toBe(true);
    expect(isWebLink('HTTP://example.org')).toBe(true);
    expect(isWebLink('mailto:x@example.org')).toBe(true);
    expect(isWebLink('tg://resolve?domain=cerbo')).toBe(true);
    expect(isWebLink('tel:+123')).toBe(true);
    expect(isWebLink('#heading')).toBe(false);
    expect(isWebLink('cerbo:object/137')).toBe(false);
    expect(isWebLink(null)).toBe(false);
  });
});

describe('installLinkGuard', () => {
  it('opens an unhandled web link in the browser and keeps the app', () => {
    const ev = click(link(`<p><a href="${YOUTUBE}"><b>video</b></a></p>`).querySelector('b')!);
    expect(ev.defaultPrevented).toBe(true);
    expect(openUrl).toHaveBeenCalledExactlyOnceWith(YOUTUBE);
  });

  it('opens a middle-clicked link in the browser, and ignores the right button', () => {
    const a = link(`<a href="${YOUTUBE}">video</a>`);
    expect(click(a, 'auxclick', { button: 1 }).defaultPrevented).toBe(true);
    expect(openUrl).toHaveBeenCalledExactlyOnceWith(YOUTUBE);
    expect(click(a, 'auxclick', { button: 2 }).defaultPrevented).toBe(false);
    expect(openUrl).toHaveBeenCalledTimes(1);
  });

  it('leaves a link its own view handled alone', () => {
    const a = link(`<a href="${YOUTUBE}">video</a>`);
    a.addEventListener('click', (e) => e.preventDefault());
    click(a);
    expect(openUrl).not.toHaveBeenCalled();
  });

  it('opens a Telegram link through the opener', () => {
    const ev = click(link('<a href="tg://resolve?domain=cerbo">telegram</a>'));
    expect(ev.defaultPrevented).toBe(true);
    expect(openUrl).toHaveBeenCalledExactlyOnceWith('tg://resolve?domain=cerbo');
  });

  it('stops any other link from navigating, without opening anything', () => {
    for (const href of ['other/page.md', 'cerbo:object/137', 'file:///etc/passwd', '#']) {
      expect(click(link(`<a href="${href}">x</a>`)).defaultPrevented).toBe(true);
    }
    expect(openUrl).not.toHaveBeenCalled();
  });

  it('in the Write mode opens a web link only on Ctrl/Cmd or the middle button', () => {
    const a = link(`<div class="cm-editor"><table><tr><td><a href="${YOUTUBE}">video</a></td></tr></table></div>`);
    expect(click(a).defaultPrevented).toBe(true);
    expect(openUrl).not.toHaveBeenCalled();
    click(a, 'click', { ctrlKey: true });
    click(a, 'click', { metaKey: true });
    click(a, 'auxclick', { button: 1 });
    expect(openUrl).toHaveBeenCalledTimes(3);
  });

  it('stops guarding once removed', () => {
    remove();
    expect(click(link(`<a href="${YOUTUBE}">video</a>`)).defaultPrevented).toBe(false);
    expect(openUrl).not.toHaveBeenCalled();
  });
});
