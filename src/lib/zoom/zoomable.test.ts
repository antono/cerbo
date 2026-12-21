// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { svgSize, zoomTarget } from './zoomable';

function surface(html: string): HTMLElement {
  const root = document.createElement('div');
  root.innerHTML = html;
  document.body.append(root);
  return root;
}

describe('zoomTarget', () => {
  it('opens a picture', () => {
    const root = surface('<p><img src="asset://a.png" alt="A"></p>');
    expect(zoomTarget(root.querySelector('img'), root)).toEqual({ kind: 'image', src: 'asset://a.png', alt: 'A' });
  });

  it('leaves a linked picture to its link', () => {
    const root = surface('<a href="https://example.org"><img src="asset://a.png"></a>');
    expect(zoomTarget(root.querySelector('img'), root)).toBeNull();
  });

  it('opens a drawn diagram with its viewBox size', () => {
    const root = surface('<div class="mermaid-diagram"><svg viewBox="0 0 137 50"><g><text>x</text></g></svg></div>');
    const t = zoomTarget(root.querySelector('text'), root);
    expect(t?.kind).toBe('svg');
    expect(t && t.kind === 'svg' ? [t.w, t.h] : null).toEqual([137, 50]);
  });

  it('ignores a diagram that failed to draw and plain text', () => {
    const root = surface('<div class="mermaid-diagram" data-mermaid-error><pre>bad</pre></div><p>text</p>');
    expect(zoomTarget(root.querySelector('pre'), root)).toBeNull();
    expect(zoomTarget(root.querySelector('p'), root)).toBeNull();
  });
});

it('falls back to the box when an SVG has no viewBox', () => {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  expect(svgSize(svg)).toEqual({ w: 300, h: 150 });
});
