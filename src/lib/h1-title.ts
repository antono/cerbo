/** The text of a leading `# Title` line, as [start, end) offsets; null without one. */
export function h1TitleRange(text: string): [number, number] | null {
  const match = /^# (.*)/.exec(text);
  if (!match) return null;
  return [2, 2 + match[1].trimEnd().length];
}
