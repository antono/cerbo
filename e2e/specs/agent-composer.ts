// The agent composer's field is a contenteditable (change
// `inline-page-mentions`), so WebDriver's setValue/getValue do not fit it.
// Text goes in the way typing does (`insertText`: beforeinput and input
// events), as browser.keys drops repeated characters in WebKitWebDriver.
import { $, browser } from '@wdio/globals';

const FIELD = '[data-testid="agent-input"]';

/** Put `text` in the composer: replacing what it holds, or (`append`) after it. */
export async function typeInComposer(text: string, append = false): Promise<void> {
  await $(FIELD).click();
  await browser.execute(
    (sel, t, add) => {
      const field = document.querySelector(sel) as HTMLElement;
      field.focus();
      const range = document.createRange();
      range.selectNodeContents(field);
      if (add) range.collapse(false);
      const selection = window.getSelection()!;
      selection.removeAllRanges();
      selection.addRange(range);
      if (t) document.execCommand('insertText', false, t);
      else if (!add) document.execCommand('delete');
    },
    FIELD,
    text,
    append,
  );
}

/** Empty the composer. */
export const clearComposer = () => typeInComposer('');

/** What the composer shows, line breaks as `\n` and pills as their titles. */
export function composerText(): Promise<string> {
  return browser.execute((sel) => (document.querySelector(sel) as HTMLElement).innerText.replace(/\n$/, ''), FIELD);
}
