/**
 * Grow a textarea to fit its text. The textarea is `border-box`, so the
 * border must be added to `scrollHeight` or the content overflows by the
 * border width and a scrollbar appears. Past the CSS `max-height` the field
 * stops growing and only then scrolls vertically.
 */
export function fitToContent(input: HTMLTextAreaElement): void {
  input.style.height = 'auto';
  const border = input.offsetHeight - input.clientHeight;
  const needed = input.scrollHeight + border;
  const max = parseFloat(getComputedStyle(input).maxHeight);
  const capped = Number.isFinite(max) && needed > max;
  input.style.height = `${capped ? max : needed}px`;
  input.style.overflowY = capped ? 'auto' : 'hidden';
}
