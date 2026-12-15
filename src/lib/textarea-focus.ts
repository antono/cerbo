interface TextareaLike {
  focus(options?: FocusOptions): void;
  setSelectionRange(start: number, end: number): void;
}

export function focusTextareaAtOffset(textarea: TextareaLike, offset: number, end = offset) {
  try {
    textarea.focus({ preventScroll: true });
  } catch {
    textarea.focus();
  }
  textarea.setSelectionRange(offset, end);
}

/** The text of a leading `# Title` line, as [start, end) offsets; null without one. */
export function h1TitleRange(text: string): [number, number] | null {
  const match = /^# (.*)/.exec(text);
  if (!match) return null;
  return [2, 2 + match[1].trimEnd().length];
}
