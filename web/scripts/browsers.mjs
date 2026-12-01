// Tries the phone app in Chromium, Firefox and WebKit at a phone's size
// against a relay from `wrangler dev` and the stand-in desktop, and says what
// moved that should not have. Run with `npm run test:browsers [browser]`; it
// needs the browsers (`npx playwright install firefox webkit chromium`). A
// browser that cannot start is reported as not tried, never as passed.
import { spawn } from 'node:child_process';
import { chromium, firefox, webkit } from 'playwright';

const PORT = 8799;
const origin = `http://localhost:${PORT}`;
const only = process.argv[2];

/** @param {string[]} args @param {RegExp} ready */
function start(args, ready) {
  const child = spawn('npx', args, { cwd: new URL('..', import.meta.url).pathname, stdio: ['ignore', 'pipe', 'pipe'], detached: true });
  return new Promise((resolve, reject) => {
    let output = '';
    const look = (/** @type {Buffer} */ chunk) => {
      output += chunk.toString();
      const found = ready.exec(output);
      if (found) resolve({ child, found });
    };
    running.add(child);
    child.stdout.on('data', look);
    child.stderr.on('data', look);
    child.on('exit', () => reject(new Error(`exited early:\n${output}`)));
    setTimeout(() => reject(new Error(`not ready:\n${output}`)), 60000);
  });
}

/**
 * What the page looks like, from the bar to the composer.
 * @param {import('playwright').Page} page
 */
function measure(page) {
  return page.evaluate(() => {
    const top = (/** @type {string} */ selector) => document.querySelector(selector)?.getBoundingClientRect().top ?? NaN;
    const bottom = (/** @type {string} */ selector) => document.querySelector(selector)?.getBoundingClientRect().bottom ?? NaN;
    const scroll = document.getElementById('scroll');
    const root = document.scrollingElement;
    return {
      bar: top('.bar'),
      composer: bottom('#composer'),
      scrollTop: scroll?.scrollTop ?? NaN,
      logGrows: (scroll?.scrollHeight ?? 0) > (scroll?.clientHeight ?? 0),
      pageScrolls: (root?.scrollHeight ?? 0) > (root?.clientHeight ?? 0) + 1,
      windowScroll: window.scrollY,
      viewport: window.innerHeight,
      across: window.innerWidth,
      barWide: document.querySelector('.bar')?.getBoundingClientRect().width ?? NaN,
      settingsRight: document.getElementById('open-settings')?.getBoundingClientRect().right ?? NaN,
    };
  });
}

/**
 * @param {import('playwright').Page} page
 * @param {string} name
 * @returns {Promise<string[]>} what went wrong
 */
async function exercise(page, name) {
  /** @type {string[]} */
  const problems = [];
  const fail = (/** @type {string} */ what) => problems.push(`${name}: ${what}`);
  // The app opens on the session that asks, with its permission sheet over it, and no home page.
  await page.waitForSelector('#permission-sheet[open]', { timeout: 15000 });
  if ((await page.locator('dialog[open]').count()) !== 1) fail('more than one sheet is open');
  await page.click('[data-close="permission-sheet"]');
  await page.waitForSelector('#ask-banner:not([hidden])', { timeout: 3000 });
  // The streaming session: a message grows a word at a time for about four seconds.
  await page.click('#open-sessions');
  await page.locator('#sheet-sessions .card').nth(1).click({ timeout: 8000 });
  await page.waitForSelector('#chat:not([hidden]) .row', { timeout: 8000 });
  if (!(await page.locator('#chips').isHidden())) fail('chips show for a session Vortex sent no controls for');
  const start = await measure(page);
  if (start.pageScrolls) fail('the page itself scrolls');
  if (Math.abs(start.composer - start.viewport) > 1) fail(`the composer is not at the bottom (${start.composer} of ${start.viewport})`);
  if (Math.abs(start.barWide - start.across) > 1 || start.settingsRight > start.across) fail(`the bar is wider than the screen (${start.barWide} of ${start.across})`);
  if (start.bar !== 0) fail(`the bar is not at the top (${start.bar})`);
  await page.evaluate(() => window.scrollTo(0, 150));
  if ((await measure(page)).windowScroll !== 0) fail('the window can be scrolled');

  // Sampled while it grows: nothing outside the log may move.
  for (let i = 0; i < 40; i++) {
    const sample = await measure(page);
    if (sample.bar !== start.bar || Math.abs(sample.composer - start.composer) > 0.5) {
      fail(`the bar or composer moved while a message grew (${sample.bar}, ${sample.composer})`);
      break;
    }
    await page.waitForTimeout(100);
  }

  // A log that has something to scroll, followed at its end.
  await page.evaluate(() => {
    const log = document.getElementById('log');
    for (let i = 0; i < 40; i++) {
      const row = document.createElement('li');
      row.className = 'row notice';
      row.textContent = `filler ${i}`;
      log?.append(row);
    }
    const scroll = document.getElementById('scroll');
    if (scroll) scroll.scrollTop = scroll.scrollHeight;
  });
  if (!(await measure(page)).logGrows) fail('the log does not scroll');
  // The user reads further up: new text must not pull them down.
  await page.evaluate(() => {
    const scroll = document.getElementById('scroll');
    if (scroll) scroll.scrollTop = 0;
  });
  await page.waitForTimeout(300);
  if ((await measure(page)).scrollTop > 5) fail('the log was pulled from the top');

  // The close control of a sheet works without invoker commands.
  await page.click('#open-settings');
  await page.click('[data-close="settings-sheet"]');
  const closed = await page.evaluate(() => !(/** @type {HTMLDialogElement} */ (document.getElementById('settings-sheet'))).open);
  if (!closed) fail('a sheet does not close from its close control');
  problems.push(...(await controlsFlow(page, name)));
  return problems;
}

/**
 * Changing what a session is set to, stopping it, answering its questions
 * and starting another, each from a sheet.
 * @param {import('playwright').Page} page
 * @param {string} name
 * @returns {Promise<string[]>}
 */
async function controlsFlow(page, name) {
  /** @type {string[]} */
  const problems = [];
  const fail = (/** @type {string} */ what) => problems.push(`${name}: ${what}`);
  const text = (/** @type {string} */ selector) => page.locator(selector).first().innerText();
  await page.click('#open-sessions');
  await page.locator('#sheet-sessions .card').nth(0).click();
  // Watching it again asks again, and the request opens its sheet since none is open.
  await page.waitForSelector('#permission-sheet[open]', { timeout: 8000 });
  await page.click('[data-close="permission-sheet"]');
  await page.waitForSelector('#chips:not([hidden]) .chip', { timeout: 8000 });
  await page.locator('.chip').first().click();
  await page.waitForSelector('#controls-sheet[open]');
  await page.locator('#controls-sheet label.option', { hasText: 'Sonnet 5.5' }).click();
  await page.waitForFunction(() => document.querySelector('.chip')?.textContent?.includes('Sonnet'), null, { timeout: 5000 });
  if (!(await text('.chip')).includes('Sonnet')) fail('the model chip does not show the model chosen');
  // The turn runs three seconds after watching; the account may not change then.
  await page.waitForSelector('.chip.stop', { timeout: 8000 });
  await page.locator('#controls-sheet label.option', { hasText: 'work@example.com' }).click();
  await page.waitForSelector('#toast:not([hidden])', { timeout: 5000 });
  if (!(await text('.chip')).includes('Sonnet') || (await page.locator('#controls-sheet input[name="account"]:checked').getAttribute('value')) !== 'me') {
    fail('a refused choice was not given back');
  }
  await page.click('[data-close="controls-sheet"]');
  await page.click('.chip.stop');
  await page.waitForFunction(() => !document.querySelector('.chip.stop'), null, { timeout: 5000 });
  // The agent asks questions while no sheet is open: the sheet opens, and cannot be sent half answered.
  await page.waitForSelector('#questions-sheet[open]', { timeout: 10000 });
  if (!(await page.locator('#send-answers').isDisabled())) fail('questions can be sent unanswered');
  await page.locator('#questions-sheet label.option', { hasText: 'vitest' }).click();
  await page.locator('#questions-sheet label.option', { hasText: 'Types' }).click();
  await page.locator('#questions-sheet label.option', { hasText: 'Lint' }).click();
  if (await page.locator('#send-answers').isDisabled()) fail('answered questions cannot be sent');
  await page.click('#send-answers');
  // A new session is asked for from a sheet over a sheet, and followed once it appears.
  await page.click('#open-sessions');
  await page.click('#new-session');
  await page.waitForSelector('#new-sheet[open]');
  if ((await page.locator('dialog[open]').count()) !== 1) fail('the new session sheet opened over another sheet');
  await page.locator('#new-sheet label.option', { hasText: 'Default account' }).click();
  await page.click('#start-session');
  await page.waitForFunction(() => document.getElementById('title')?.textContent === 'New session', null, { timeout: 5000 });
  const after = await measure(page);
  if (after.pageScrolls) fail('the page scrolls after the sheets');
  return problems;
}

/** @type {Set<import('node:child_process').ChildProcess>} */
const running = new Set();
/** Ends the relay and the stand-in with everything they started, so the port is free for the next run. */
function stop() {
  for (const child of running) if (child.pid) process.kill(-child.pid, 'SIGKILL');
}
process.on('uncaughtException', (error) => {
  stop();
  throw error;
});
const relay = await start(['wrangler', 'dev', '--port', String(PORT), '--local'], /Ready on/);
const desktop = await start(['node', 'scripts/desktop.mjs', origin], /(http:\/\/\S+#v=1\S+)/);
const link = desktop.found[1];
/** @type {string[]} */
const problems = [];
/** @type {string[]} */
const skipped = [];

for (const [name, kind] of Object.entries({ chromium, firefox, webkit })) {
  if (only && only !== name) continue;
  /** @type {import('playwright').Browser} */
  let browser;
  try {
    browser = await kind.launch();
  } catch (error) {
    console.log(name, 'not tried: it did not start here:', String(error).split('\n')[0]);
    skipped.push(name);
    continue;
  }
  const context = await browser.newContext({ viewport: { width: 390, height: 700 }, hasTouch: true });
  const page = await context.newPage();
  /** @type {string[]} */
  const errors = [];
  page.on('pageerror', (error) => errors.push(String(error)));
  await page.goto(link);
  const found = await exercise(page, name);
  await page.screenshot({ path: `/tmp/phone-${name}.png` });
  console.log(name, found.length === 0 ? 'ok' : found.join('; '), errors.length ? `errors: ${errors}` : '');
  problems.push(...found, ...errors.map((error) => `${name}: ${error}`));
  await browser.close();
}

stop();
if (problems.length > 0) {
  console.error(problems.join('\n'));
  process.exit(1);
}
console.log(`nothing moved that should stay${skipped.length ? ` (not tried: ${skipped.join(', ')})` : ''}`);
