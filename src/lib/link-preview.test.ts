// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { installLinkPreview } from './link-preview';

let remove: () => void;

beforeEach(() => {
  remove = installLinkPreview(document);
});
afterEach(() => {
  remove();
  document.body.innerHTML = '';
});

function link(html: string): HTMLElement {
  const wrap = document.createElement('div');
  wrap.innerHTML = html;
  document.body.appendChild(wrap);
  return wrap.querySelector('a')!;
}

function popover(): HTMLElement | null {
  return document.querySelector('[data-testid="link-href-popover"]');
}

describe('link address popover', () => {
  it('shows the address on hover and hides it when the pointer leaves', () => {
    const a = link('<a href="https://example.org/137"><b>link</b></a>');
    expect(popover()?.hidden).toBe(true);
    a.querySelector('b')!.dispatchEvent(new MouseEvent('mouseover', { bubbles: true }));
    expect(popover()?.hidden).toBe(false);
    expect(popover()?.textContent).toBe('https://example.org/137');

    // Moving inside the same link keeps it; leaving for the body hides it.
    a.querySelector('b')!.dispatchEvent(new MouseEvent('mouseout', { bubbles: true, relatedTarget: a }));
    expect(popover()?.hidden).toBe(false);
    a.dispatchEvent(new MouseEvent('mouseout', { bubbles: true, relatedTarget: document.body }));
    expect(popover()?.hidden).toBe(true);
    expect(popover()?.textContent).toBe('');
  });

  it('shows a Telegram link address', () => {
    const a = link('<a href="tg://resolve?domain=cerbo">telegram</a>');
    a.dispatchEvent(new MouseEvent('mouseover', { bubbles: true }));
    expect(popover()?.textContent).toBe('tg://resolve?domain=cerbo');
  });

  it('shows on keyboard focus and hides on blur, Escape and scroll', () => {
    const a = link('<a href="https://example.org/137">link</a>');
    a.dispatchEvent(new FocusEvent('focusin', { bubbles: true }));
    expect(popover()?.hidden).toBe(false);
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(popover()?.hidden).toBe(true);
    a.dispatchEvent(new FocusEvent('focusin', { bubbles: true }));
    a.dispatchEvent(new FocusEvent('focusout', { bubbles: true, relatedTarget: document.body }));
    expect(popover()?.hidden).toBe(true);
    a.dispatchEvent(new FocusEvent('focusin', { bubbles: true }));
    document.dispatchEvent(new Event('scroll', { bubbles: true }));
    expect(popover()?.hidden).toBe(true);
  });

  it('ignores placeholder anchors and removes itself', () => {
    const a = link('<a href="#">wiki</a>');
    a.dispatchEvent(new MouseEvent('mouseover', { bubbles: true }));
    expect(popover()?.hidden).toBe(true);
    remove();
    expect(popover()).toBeNull();
  });
});
