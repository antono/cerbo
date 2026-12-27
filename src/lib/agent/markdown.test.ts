// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));

const { linkTarget } = await import('./markdown');

const UUID = '0b5e7f2a-1c3d-4e5f-8a9b-0c1d2e3f4a5b';
const VAULT = '7d1e2f3a-4b5c-4d6e-8f70-819a2b3c4d5e';
const OTHER = 'aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee';

describe('linkTarget', () => {
  it('opens web and mail links outside the app', () => {
    expect(linkTarget('https://example.com/137', VAULT)).toEqual({ kind: 'external', url: 'https://example.com/137' });
    expect(linkTarget('mailto:a@b.c', VAULT).kind).toBe('external');
    expect(linkTarget('tg://resolve?domain=cerbo', VAULT)).toEqual({ kind: 'external', url: 'tg://resolve?domain=cerbo' });
  });

  it('opens objects of this vault, relative or absolute', () => {
    expect(linkTarget(`cerbo:///${UUID}`, VAULT)).toEqual({ kind: 'object', vault: null, uuid: UUID });
    expect(linkTarget(`cerbo://${VAULT}/${UUID}`, VAULT)).toEqual({ kind: 'object', vault: null, uuid: UUID });
  });

  it('opens the vocabulary of a term', () => {
    expect(linkTarget(`cerbo:///${UUID}#Recipe`, VAULT)).toEqual({ kind: 'object', vault: null, uuid: UUID });
  });

  it('names the vault of an object in another vault', () => {
    expect(linkTarget(`cerbo://${OTHER}/${UUID}`, VAULT)).toEqual({ kind: 'object', vault: OTHER, uuid: UUID });
  });

  it('does nothing for system URIs, relative paths and javascript', () => {
    expect(linkTarget('cerbo://system/guide/usage', VAULT).kind).toBe('none');
    expect(linkTarget('notes/page.md', VAULT).kind).toBe('none');
    expect(linkTarget('javascript:alert(137)', VAULT).kind).toBe('none');
    expect(linkTarget(null, VAULT).kind).toBe('none');
  });

  it('scrolls to anchors', () => {
    expect(linkTarget('#top', VAULT)).toEqual({ kind: 'anchor', id: 'top' });
  });
});

describe('renderAgentMarkdown', () => {
  it('leaves no script element and no onerror attribute', async () => {
    const { renderAgentMarkdown } = await import('./markdown');
    const html = renderAgentMarkdown('<script>alert(137)</script>\n\n<img src=x onerror="alert(137)">\n\nhi');
    const doc = new DOMParser().parseFromString(html, 'text/html');
    expect(doc.querySelector('script')).toBeNull();
    expect(doc.querySelector('img')).toBeNull();
    expect(doc.querySelector('[onerror]')).toBeNull();
    expect(doc.body.textContent).toContain('hi');
  });

  it('strips onerror and javascript: links that markdown itself would build', async () => {
    const { renderAgentMarkdown, sanitizeAgentHtml } = await import('./markdown');
    const md = renderAgentMarkdown('![a" onerror="alert(137)](x.png) [l](javascript:alert(137))');
    expect(new DOMParser().parseFromString(md, 'text/html').querySelector('[onerror]')).toBeNull();
    expect(md).not.toContain('href="javascript:');
    // The sanitizer on its own, for HTML that did not come through markdown-it.
    const raw = sanitizeAgentHtml('<p>intro</p><img src="x" onerror="alert(137)"><script>alert(137)</script><a href="javascript:alert(137)">l</a>');
    expect(raw).not.toContain('onerror');
    expect(raw).not.toContain('<script');
    expect(raw).not.toContain('javascript:');
  });

  it('keeps a tg: link through sanitizing', async () => {
    const { renderAgentMarkdown } = await import('./markdown');
    const html = renderAgentMarkdown('[Telegram](tg://resolve?domain=cerbo)');
    expect(html).toContain('href="tg://resolve?domain=cerbo"');
  });

  it('renders a GFM table', async () => {
    const { renderAgentMarkdown } = await import('./markdown');
    const html = renderAgentMarkdown('| a | b |\n|---|---|\n| 1 | 137 |');
    const doc = new DOMParser().parseFromString(html, 'text/html');
    expect([...doc.querySelectorAll('th')].map((e) => e.textContent)).toEqual(['a', 'b']);
    expect([...doc.querySelectorAll('td')].map((e) => e.textContent)).toEqual(['1', '137']);
  });

  it('keeps the language of a code block for the header and the highlighter', async () => {
    const { renderAgentMarkdown } = await import('./markdown');
    const html = renderAgentMarkdown('```ts\nconst a = 137;\n```');
    expect(html).toContain('data-lang="ts"');
    expect(html).toContain('language-ts');
  });
});
