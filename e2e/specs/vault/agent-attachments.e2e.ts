import { $, browser, expect } from '@wdio/globals';
import { writeAgentScript } from '../../session.ts';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';

// Change `agent-attachments`: files come into the composer by paste, by drop
// and by the attach button, wait as chips and go to the agent in the form it
// takes. The fake agent (standing in for OpenCode) reports the blocks it got
// (`blocks`): `image …` for an image block, `link …` for a resource link.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);

const LINKS_ONLY = { turns: [[{ do: 'blocks' }]] };
const TAKES_IMAGES = {
  prompt_capabilities: { image: true, audio: false, embeddedContext: true },
  turns: [[{ do: 'blocks' }]],
};
const BUSY_FIRST = { turns: [[{ do: 'wait_cancel' }], [{ do: 'blocks' }]] };

function texts(selector: string): Promise<string[]> {
  return browser.execute((sel) => Array.from(document.querySelectorAll(sel)).map((el) => (el.textContent ?? '').trim()), selector);
}

async function waitForAgentText(fragment: string) {
  try {
    await browser.waitUntil(
      async () => (await texts('[data-testid="agent-message"][data-role="agent"]')).some((t) => t.includes(fragment)),
      { timeout: 20_000 },
    );
  } catch {
    const feed = await texts('[data-testid="agent-panel"]');
    throw new Error(`the agent never said "${fragment}"; the panel shows: ${feed[0]?.slice(0, 800)}`);
  }
}

type How = 'paste' | 'drop' | 'choose';

/**
 * Bring a file of `size` bytes into the composer the way a person would:
 * a paste into the field, a drop on the composer, or the file chooser's
 * answer (the chooser itself is the system's and cannot be driven).
 */
async function bring(how: How, name: string, type: string, size = 4) {
  await browser.execute(
    (how, name, type, size) => {
      const bytes = new Uint8Array(size);
      bytes.set([137, 80, 78, 71].slice(0, Math.min(4, size)));
      const transfer = new DataTransfer();
      transfer.items.add(new File([bytes], name, { type }));
      if (how === 'paste') {
        const field = document.querySelector('[data-testid="agent-input"]') as HTMLElement;
        field.focus();
        field.dispatchEvent(new ClipboardEvent('paste', { clipboardData: transfer, bubbles: true, cancelable: true }));
      } else if (how === 'drop') {
        const composer = document.querySelector('[data-testid="agent-composer"]') as HTMLElement;
        composer.dispatchEvent(new DragEvent('drop', { dataTransfer: transfer, bubbles: true, cancelable: true }));
      } else {
        const picker = document.querySelector('[data-testid="agent-attach-input"]') as HTMLInputElement;
        picker.files = transfer.files;
        picker.dispatchEvent(new Event('change', { bubbles: true }));
      }
    },
    how,
    name,
    type,
    size,
  );
}

const chipNames = () =>
  browser.execute(() =>
    Array.from(document.querySelectorAll('[data-testid="agent-attachment-chip"]')).map((el) => el.getAttribute('data-name') ?? ''),
  );

async function waitForChips(names: string[]) {
  await browser.waitUntil(async () => JSON.stringify(await chipNames()) === JSON.stringify(names), {
    timeout: 10_000,
    timeoutMsg: `the composer never showed the attachments ${JSON.stringify(names)}`,
  });
}

async function typeText(text: string) {
  await byTestId('agent-input').click();
  await browser.execute((t) => {
    const field = document.querySelector('[data-testid="agent-input"]') as HTMLElement;
    field.focus();
    document.execCommand('insertText', false, t);
  }, text);
}

async function pressSend() {
  await byTestId('agent-send').waitForEnabled({ timeout: 30_000 });
  await byTestId('agent-send').click();
}

/** The names on the attachment chips of the last message the person sent. */
const sentFiles = () =>
  browser.execute(() => {
    const messages = document.querySelectorAll('[data-testid="agent-message"][data-role="user"]');
    const last = messages[messages.length - 1];
    return last ? Array.from(last.querySelectorAll('[data-testid="agent-message-file"]')).map((el) => (el.textContent ?? '').trim()) : [];
  });

async function newSession(script: unknown) {
  writeAgentScript(script);
  await byTestId('agent-new-session').click();
}

describe('Attachments in the agent composer', () => {
  before(async () => {
    writeAgentScript(LINKS_ONLY);
    await byTestId('right-tab-agent').waitForDisplayed({ timeout: 30_000 });
    await byTestId('right-tab-agent').click();
    await browser.waitUntil(async () => (await byTestId('agent-panel').getAttribute('data-view')) === 'ready', {
      timeout: 30_000,
      timeoutMsg: 'the agent panel did not become ready',
    });
    await byTestId('agent-new-session').click();
  });

  after(async () => {
    await asDesktop();
  });

  it('a pasted picture becomes a chip with a thumbnail, and the text stays', async () => {
    await typeText('look at this');
    await bring('paste', 'shot.png', 'image/png');
    await waitForChips(['shot.png']);
    expect(await byTestId('agent-attachment-thumb').isExisting()).toBe(true);
    expect((await texts('[data-testid="agent-input"]'))[0]).toBe('look at this');
    await expectOnScreen('[data-testid="agent-attachment-chip"]');
    await expectOnScreen('[data-testid="agent-attach"]');
  });

  it('pasted text is still plain text and no attachment', async () => {
    await browser.execute(() => {
      const field = document.querySelector('[data-testid="agent-input"]') as HTMLElement;
      const transfer = new DataTransfer();
      transfer.setData('text/plain', ' closely');
      transfer.setData('text/html', '<b> closely</b>');
      field.dispatchEvent(new ClipboardEvent('paste', { clipboardData: transfer, bubbles: true, cancelable: true }));
    });
    expect((await texts('[data-testid="agent-input"]'))[0]).toBe('look at this closely');
    expect(await browser.execute(() => document.querySelector('[data-testid="agent-input"] b') !== null)).toBe(false);
    expect(await chipNames()).toEqual(['shot.png']);
  });

  it('a removed attachment is gone', async () => {
    await byTestId('agent-attachment-remove').click();
    await waitForChips([]);
  });

  it('a file over 10 MiB is not attached, and the composer says why', async () => {
    await bring('paste', 'big.bin', 'application/octet-stream', 11 * 1024 * 1024);
    await byTestId('agent-attachment-problem').waitForDisplayed({ timeout: 10_000 });
    expect(await byTestId('agent-attachment-problem').getText()).toContain('at most 10 MiB');
    expect(await chipNames()).toEqual([]);
  });

  it('a dropped and a chosen file go out with the text, as links for an agent that takes no pictures', async () => {
    await bring('drop', 'notes.txt', 'text/plain', 3);
    await bring('choose', 'shot.png', 'image/png');
    await waitForChips(['notes.txt', 'shot.png']);
    expect(await byTestId('agent-attachment-problem').isExisting()).toBe(false);
    await pressSend();
    await waitForAgentText('link shot.png image/png 4 file://');
    const said = (await texts('[data-testid="agent-message"][data-role="agent"]')).join('\n');
    expect(said).toContain('link notes.txt text/plain 3 file://');
    expect(said).toContain('read 4 bytes');
    expect(await sentFiles()).toEqual(['notes.txt', 'shot.png']);
    await waitForChips([]);
    expect((await texts('[data-testid="agent-input"]'))[0]).toBe('');
  });

  it('a message can be its attachment alone, and an agent that takes pictures gets the picture', async () => {
    await newSession(TAKES_IMAGES);
    await bring('paste', 'cat.png', 'image/png');
    await waitForChips(['cat.png']);
    await pressSend();
    await waitForAgentText('image image/png 8 file://');
    expect(await sentFiles()).toEqual(['cat.png']);
    await waitForChips([]);
  });

  it('cancelling the turn brings a waiting attachment back', async () => {
    await newSession(BUSY_FIRST);
    await typeText('first');
    await pressSend();
    await byTestId('agent-cancel').waitForExist({ timeout: 20_000 });
    await typeText('second');
    await bring('paste', 'later.png', 'image/png');
    await waitForChips(['later.png']);
    await byTestId('agent-send').click();
    await byTestId('agent-queued-item').waitForExist({ timeout: 10_000 });
    await waitForChips([]);
    await byTestId('agent-cancel').click();
    await waitForChips(['later.png']);
    expect((await texts('[data-testid="agent-input"]'))[0]).toBe('second');
    await byTestId('agent-cancel').waitForExist({ reverse: true, timeout: 20_000 });
    await byTestId('agent-attachment-remove').click();
    await browser.execute(() => {
      const field = document.querySelector('[data-testid="agent-input"]') as HTMLElement;
      field.replaceChildren();
      field.dispatchEvent(new InputEvent('input', { bubbles: true }));
    });
  });

  describe('on a phone', () => {
    before(async () => {
      writeAgentScript(TAKES_IMAGES);
      await asPhone();
      // The right panel is a sheet on a phone: open it on the Agent tab.
      await $('[data-testid="toolbar-more"]').click();
      const entry = $('.row-menu .menu-item[data-action="panel.right"]');
      await entry.waitForDisplayed({ timeout: 5_000 });
      await entry.click();
      const sheet = byTestId('right-panel-sheet');
      await sheet.waitForDisplayed({ timeout: 5_000 });
      await sheet.$('[data-testid="right-tab-agent"]').click();
      await byTestId('agent-panel').waitForDisplayed({ timeout: 10_000 });
      await byTestId('agent-new-session').click();
    });

    it('the attach button, the chip and the sent file are on screen', async () => {
      await byTestId('agent-input').waitForDisplayed({ timeout: 20_000 });
      await expectOnScreen('[data-testid="agent-attach"]');
      await bring('choose', 'phone-photo.png', 'image/png');
      await waitForChips(['phone-photo.png']);
      await expectOnScreen('[data-testid="agent-attachment-chip"]');
      await expectOnScreen('[data-testid="agent-attachment-remove"]');
      await expectOnScreen('[data-testid="agent-send"]');
      await pressSend();
      await waitForAgentText('image image/png 8 file://');
      expect(await sentFiles()).toEqual(['phone-photo.png']);
      await expectOnScreen('[data-testid="agent-message-file"]');
    });
  });
});
