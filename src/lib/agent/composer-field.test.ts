// @vitest-environment jsdom
import { beforeEach, describe, expect, it } from 'vitest';
import { mentionLink } from './composer';
import { caretToEnd, fieldTrigger, insertPill, pillBeforeCaret, readField, writeField } from './composer-field';

const UUID = '00000000-0000-4000-8000-000000000137';
const VENDOR = { title: 'Vendor onboarding', uuid: UUID };

let root: HTMLDivElement;

beforeEach(() => {
  document.body.replaceChildren();
  root = document.createElement('div');
  root.contentEditable = 'true';
  document.body.append(root);
});

function caretAt(node: Node, offset: number) {
  const range = document.createRange();
  range.setStart(node, offset);
  range.collapse(true);
  const selection = document.getSelection()!;
  selection.removeAllRanges();
  selection.addRange(range);
}

describe('readField and writeField', () => {
  it('round-trips text, line breaks and pills', () => {
    const text = `compare ${mentionLink('Vendor onboarding', UUID)} with\nlast year`;
    writeField(root, text);
    expect(root.querySelectorAll('.mention-pill')).toHaveLength(1);
    expect(root.querySelector('.mention-pill')!.textContent).toBe('Vendor onboarding');
    expect(root.querySelector('.mention-pill')!.getAttribute('contenteditable')).toBe('false');
    expect(readField(root)).toBe(text);
  });

  it('keeps a trailing empty line', () => {
    writeField(root, 'a\n');
    expect(root.innerHTML).toBe('a<br><br>');
    expect(readField(root)).toBe('a\n');
  });

  it('reads an empty field as empty, and a lone <br> as empty', () => {
    expect(readField(root)).toBe('');
    root.innerHTML = '<br>';
    expect(readField(root)).toBe('');
  });

  it('reads lines a browser wrapped in blocks', () => {
    root.innerHTML = 'one<div>two</div><div>three</div>';
    expect(readField(root)).toBe('one\ntwo\nthree');
  });
});

describe('fieldTrigger and insertPill', () => {
  it('replaces the typed @query with a pill and a space, caret after it', () => {
    root.textContent = 'compare @ven';
    caretAt(root.firstChild!, 12);
    const trigger = fieldTrigger(root)!;
    expect(trigger.query).toBe('ven');
    insertPill(trigger, VENDOR);
    expect(readField(root)).toBe(`compare ${mentionLink('Vendor onboarding', UUID)} `);
    const selection = document.getSelection()!;
    expect(selection.anchorNode!.textContent).toBe(' ');
    expect(selection.anchorOffset).toBe(1);
  });

  it('keeps the text after the caret and reuses its space', () => {
    root.textContent = 'see @ve please';
    caretAt(root.firstChild!, 7);
    insertPill(fieldTrigger(root)!, VENDOR);
    expect(readField(root)).toBe(`see ${mentionLink('Vendor onboarding', UUID)} please`);
  });

  it('finds no trigger outside an @word', () => {
    root.textContent = 'mail me@example';
    caretAt(root.firstChild!, 15);
    expect(fieldTrigger(root)).toBeNull();
  });
});

describe('pillBeforeCaret', () => {
  it('finds the pill right before the caret', () => {
    writeField(root, `a ${mentionLink('B', UUID)}`);
    caretToEnd(root);
    expect(pillBeforeCaret(root)?.dataset.title).toBe('B');
  });

  it('finds the pill when the caret starts the text after it', () => {
    writeField(root, `${mentionLink('B', UUID)} x`);
    caretAt(root.lastChild!, 0);
    expect(pillBeforeCaret(root)?.dataset.title).toBe('B');
    caretAt(root.lastChild!, 1);
    expect(pillBeforeCaret(root)).toBeNull();
  });
});
