import { $, browser, expect } from '@wdio/globals';
import { writeAgentScript } from '../../session.ts';
import { asDesktop, asPhone, enlarge, expectOnScreen, expectReachable } from '../phone.ts';
import { typeInComposer } from '../agent-composer.ts';

// Change `add-agent-model-choice`: the model and effort of a session in the
// panel header, and an agent's defaults in the panel settings, against the
// real daemon and the scripted fake agent standing in for OpenCode. The
// agent offers ACP config options like Claude's adapter (model, effort and a
// category the panel leaves out); its `config` step says the current values.

const byTestId = (id: string) => $(`[data-testid="${id}"]`);

const SCRIPT = {
  config_options: [
    {
      id: 'model',
      name: 'Model',
      category: 'model',
      type: 'select',
      currentValue: 'default',
      options: [
        { value: 'default', name: 'Default (recommended)', description: 'The agent picks' },
        { value: 'sonnet', name: 'Sonnet' },
        { value: 'haiku-137', name: 'Haiku 137' },
        { value: 'opencode-go/deepseek-v4.1-flash', name: 'OpenCode Go / DeepSeek V4.1 Flash' },
        { value: 'opencode/deepseek-v4.1-flash', name: 'OpenCode / DeepSeek V4.1 Flash' },
        { value: 'google-vertex/deepseek-v4.1-flash', name: 'Vertex / DeepSeek V4.1 Flash' },
        ...Array.from({ length: 40 }, (_, i) => ({ value: `extra-${i}`, name: `Extra model ${i}` })),
      ],
    },
    {
      id: 'effort',
      name: 'Effort',
      category: 'thought_level',
      type: 'select',
      currentValue: 'default',
      options: [
        { value: 'default', name: 'Default' },
        { value: 'low', name: 'Low' },
        { value: 'high', name: 'High' },
      ],
    },
    { id: 'fast', name: 'Fast mode', category: 'speed', type: 'select', currentValue: 'off', options: [{ value: 'off', name: 'Off' }] },
  ],
  turns: [[{ do: 'config' }]],
};

function texts(selector: string): Promise<string[]> {
  return browser.execute((sel) => Array.from(document.querySelectorAll(sel)).map((el) => (el.textContent ?? '').trim()), selector);
}

const agentMessages = () => texts('[data-testid="agent-message"][data-role="agent"]');

async function waitForAgentText(fragment: string) {
  await browser.waitUntil(async () => (await agentMessages()).some((t) => t.includes(fragment)), {
    timeout: 20_000,
    timeoutMsg: `the agent never said "${fragment}"; it said ${JSON.stringify(await agentMessages())}`,
  });
}

async function openAgentTab() {
  await byTestId('right-tab-agent').waitForDisplayed({ timeout: 30_000 });
  await byTestId('right-tab-agent').click();
  const panel = byTestId('agent-panel');
  await panel.waitForDisplayed({ timeout: 10_000 });
  await browser.waitUntil(async () => (await panel.getAttribute('data-view')) === 'ready', {
    timeout: 30_000,
    timeoutMsg: `the Agent tab never became ready (view: ${await panel.getAttribute('data-view')})`,
  });
}

async function openSettings() {
  if (!(await byTestId('agent-settings').isExisting())) await byTestId('agent-settings-toggle').click();
  await byTestId('agent-defaults').waitForDisplayed({ timeout: 10_000 });
}

async function closeSettings() {
  if (await byTestId('agent-settings').isExisting()) await byTestId('agent-settings-toggle').click();
}

async function send(text: string) {
  await typeInComposer(text);
  await byTestId('agent-send').waitForEnabled({ timeout: 30_000 });
  await byTestId('agent-send').click();
}

async function startAndSend(text: string) {
  await byTestId('agent-new-session').click();
  await browser.waitUntil(async () => (await texts('[data-testid="agent-feed-empty"]')).length === 1, {
    timeout: 20_000,
    timeoutMsg: 'the new session did not open with an empty feed',
  });
  await send(text);
}

/** Open the combobox `testid`, filter by `query` and pick `value`. */
async function pickModel(testid: string, query: string, value: string) {
  await byTestId(testid).click();
  const filter = byTestId(`${testid}-filter`);
  await filter.waitForDisplayed({ timeout: 5_000 });
  await filter.setValue(query);
  const option = $(`[data-testid="${testid}-option"][data-value="${value}"]`);
  await option.waitForDisplayed({ timeout: 5_000 });
  await option.click();
  await option.waitForExist({ reverse: true, timeout: 5_000 });
}

async function pickOption(testid: string, value: string) {
  await byTestId(testid).click();
  const option = $(`[data-testid="${testid}-option"][data-value="${value}"]`);
  await option.waitForDisplayed({ timeout: 5_000 });
  await option.click();
  await option.waitForExist({ reverse: true, timeout: 5_000 });
}

async function valueOf(testid: string): Promise<string | null> {
  return byTestId(testid).getAttribute('data-value');
}

async function waitForValue(testid: string, value: string) {
  await browser.waitUntil(async () => (await valueOf(testid)) === value, {
    timeout: 10_000,
    timeoutMsg: `${testid} did not become ${value} (it is ${await valueOf(testid)})`,
  });
}

describe('model and effort of agents', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    writeAgentScript(SCRIPT);
    await openAgentTab();
  });

  it("offers only the agent's default before its first session", async () => {
    await openSettings();
    await expect(byTestId('agent-defaults-unknown')).toBeExisting();
    expect(await valueOf('default-model')).toBe(':agent-default');
    await byTestId('default-model').click();
    await byTestId('default-model-filter').waitForDisplayed({ timeout: 5_000 });
    expect(await texts('[data-testid="default-model-option"]')).toEqual(["Agent's default"]);
    await browser.keys('Escape');
    await closeSettings();
  });

  it('shows the session model and effort and changes them for this session', async () => {
    await startAndSend('which model?');
    await waitForAgentText('config: model=default effort=default');
    await byTestId('session-choices').waitForDisplayed({ timeout: 10_000 });
    expect(await valueOf('session-model')).toBe('default');
    // The speed option is not a model or effort choice: not shown.
    expect(await byTestId('session-effort').isExisting()).toBe(true);

    await pickModel('session-model', '137', 'haiku-137');
    await waitForValue('session-model', 'haiku-137');
    await pickOption('session-effort', 'high');
    await waitForValue('session-effort', 'high');
    await send('and now?');
    await waitForAgentText('config: model=haiku-137 effort=high');
  });

  it('lists many models in pieces and filters them', async () => {
    await byTestId('session-model').click();
    await byTestId('session-model-filter').waitForDisplayed({ timeout: 5_000 });
    expect((await texts('[data-testid="session-model-option"]')).length).toBe(46);
    // Service and model in any order, with a prefix: finds DeepSeek in OpenCode Go.
    await byTestId('session-model-filter').setValue('deeps go');
    await browser.waitUntil(async () => (await texts('[data-testid="session-model-option"]')).length === 1, {
      timeout: 5_000,
      timeoutMsg: 'the flexible filter did not narrow the list',
    });
    await expect($('[data-testid="session-model-option"][data-value="opencode-go/deepseek-v4.1-flash"]')).toBeExisting();
    await byTestId('session-model-filter').setValue('Extra model 39');
    await browser.waitUntil(async () => (await texts('[data-testid="session-model-option"]')).length === 1, {
      timeout: 5_000,
      timeoutMsg: 'the filter did not narrow the list',
    });
    await browser.keys('Escape');
  });

  it('starts new sessions with the defaults chosen in the settings', async () => {
    await openSettings();
    expect(await byTestId('agent-defaults-unknown').isExisting()).toBe(false);
    await pickModel('default-model', 'sonnet', 'sonnet');
    await byTestId('agent-defaults-saved').waitForDisplayed({ timeout: 10_000 });
    await pickOption('default-effort', 'low');
    await waitForValue('default-effort', 'low');
    await closeSettings();

    await startAndSend('defaults?');
    await waitForAgentText('config: model=sonnet effort=low');
    await waitForValue('session-model', 'sonnet');

    // Back to the agent's own: new sessions are left alone.
    await openSettings();
    await pickModel('default-model', 'default', ':agent-default');
    await waitForValue('default-model', ':agent-default');
    await pickOption('default-effort', ':agent-default');
    await waitForValue('default-effort', ':agent-default');
    await closeSettings();
    await startAndSend('own?');
    await waitForAgentText('config: model=default effort=default');
  });

  it('works on a phone: the choices, the model list and the settings fit the screen', async () => {
    await asPhone();
    try {
      await $('[data-testid="toolbar-more"]').click();
      const entry = $('.row-menu .menu-item[data-action="panel.right"]');
      await entry.waitForDisplayed({ timeout: 5_000 });
      await entry.click();
      const sheet = byTestId('right-panel-sheet');
      await sheet.waitForDisplayed({ timeout: 5_000 });
      await sheet.$('[data-testid="right-tab-agent"]').click();
      await byTestId('session-choices').waitForDisplayed({ timeout: 10_000 });
      await expectOnScreen('[data-testid="session-model"]');
      await expectOnScreen('[data-testid="session-effort"]');

      await byTestId('session-model').click();
      await byTestId('session-model-filter').waitForDisplayed({ timeout: 5_000 });
      await expectOnScreen('[data-testid="session-model-filter"]');
      await byTestId('session-model-filter').setValue('go deeps');
      await expectOnScreen('[data-testid="session-model-option"][data-value="opencode-go/deepseek-v4.1-flash"]');
      await byTestId('session-model-filter').setValue('137');
      await expectOnScreen('[data-testid="session-model-option"][data-value="haiku-137"]');
      // Esc closes the list, not the sheet.
      await browser.keys('Escape');
      await byTestId('session-model-filter').waitForExist({ reverse: true, timeout: 5_000 });
      expect(await sheet.isExisting()).toBe(true);

      // A tap on a model picks it and leaves the sheet open: the list is
      // above the sheet's backdrop, which would close the sheet.
      const before = await valueOf('session-model');
      const target = before === 'haiku-137' ? 'sonnet' : 'haiku-137';
      await pickModel('session-model', target === 'sonnet' ? 'sonnet' : '137', target);
      await waitForValue('session-model', target);
      expect(await sheet.isExisting()).toBe(true);

      await byTestId('session-effort').click();
      await expectOnScreen('[data-testid="session-effort-option"][data-value="high"]');
      await browser.keys('Escape');
      await $('[data-testid="session-effort-option"][data-value="high"]').waitForExist({ reverse: true, timeout: 5_000 });
      expect(await sheet.isExisting()).toBe(true);
      const effort = (await valueOf('session-effort')) === 'low' ? 'high' : 'low';
      await pickOption('session-effort', effort);
      await waitForValue('session-effort', effort);
      expect(await sheet.isExisting()).toBe(true);

      await openSettings();
      await expectReachable('[data-testid="default-model"]');
      await expectReachable('[data-testid="default-effort"]');
      const undo = await enlarge('[data-testid="agent-settings"]');
      try {
        await expectReachable('[data-testid="default-effort"]');
      } finally {
        await undo();
      }
      await closeSettings();
      if (await sheet.isExisting()) {
        await browser.keys('Escape');
        await sheet.waitForExist({ reverse: true, timeout: 5_000 });
      }
    } finally {
      await asDesktop();
    }
  });
});
