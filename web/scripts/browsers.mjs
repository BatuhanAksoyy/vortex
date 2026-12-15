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
      tabsBottom: document.getElementById('tabs')?.getBoundingClientRect().bottom ?? NaN,
      barWide: document.querySelector('.bar')?.getBoundingClientRect().width ?? NaN,
      settingsRight: document.getElementById('open-settings')?.getBoundingClientRect().right ?? NaN,
    };
  });
}

/**
 * With SHOTS set, a picture of the screen at `what`, to look at by eye.
 * @param {import('playwright').Page} page
 * @param {string} what
 */
async function shot(page, what) {
  if (process.env.SHOTS) await page.screenshot({ path: `/tmp/phone-${what}.png` });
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
  // The app opens on the sessions, grouped by project, with a tab bar and no chat.
  await page.waitForSelector('#home:not([hidden]) .card', { timeout: 15000 });
  const home = await measure(page);
  if (home.pageScrolls) fail('the home screen scrolls the page');
  if (home.barWide !== 0) fail(`the bar shows on home (${home.barWide}): it is for a chat`);
  if (Math.abs(home.tabsBottom - home.viewport) > 1) fail(`the tab bar is not at the bottom (${home.tabsBottom} of ${home.viewport})`);
  if ((await page.locator('.project').count()) < 2) fail('sessions are not grouped by project');
  if (!(await page.locator('#tab-dot').isVisible())) fail('no mark on the tab while a session waits');
  // What a session is doing is a mark with a label for a screen reader, not words on the row.
  for (const [state, label] of [['running', 'Working'], ['asking', 'Waiting for you']]) {
    if ((await page.locator(`.card .state.${state}[role="img"][aria-label="${label}"] svg`).count()) < 1) fail(`a ${state} session shows no mark`);
    if ((await page.locator('.card .state', { hasText: label }).count()) !== 0) fail(`"${label}" is written on a row`);
  }
  // The streaming session: a message grows a word at a time for about four seconds.
  await page.locator('.card', { hasText: 'Redesign the remote app' }).click({ timeout: 8000 });
  await page.waitForSelector('#chat:not([hidden]) .row', { timeout: 8000 });
  if (!(await page.locator('#tabs').isHidden())) fail('the tab bar shows over a chat');
  if (await page.locator('#chips .chip').count()) fail('chips show for a session Vortex sent no controls for');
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

  // Following the end while a message grows, then reading further up: the app must not pull the reader back.
  const gap = () => page.evaluate(() => {
    const el = document.getElementById('scroll');
    return el ? el.scrollHeight - el.scrollTop - el.clientHeight : NaN;
  });
  if (!(await measure(page)).logGrows) fail('the log does not scroll');
  if ((await gap()) > 30) fail(`a reader at the end is not kept there (${await gap()} px short)`);
  await page.mouse.move(200, 300);
  await page.mouse.wheel(0, -90);
  await page.waitForTimeout(120);
  const up = (await measure(page)).scrollTop;
  const up_gap = await gap();
  if (up_gap < 60) fail(`the wheel did not move the log up (${up_gap} px from the end)`);
  // What the reader sees: the first row in view, and where it is.
  const inView = () => page.evaluate(() => {
    const view = document.getElementById('scroll')?.getBoundingClientRect().top ?? 0;
    const row = Array.from(document.querySelectorAll('#log > li')).find((li) => li.getBoundingClientRect().bottom > view + 1);
    return { text: row?.textContent?.slice(0, 40) ?? '', top: row?.getBoundingClientRect().top ?? NaN };
  });
  const seen = await inView();
  // A row far above grows; the reader must stay on what they read.
  await page.waitForFunction(() => document.getElementById('log')?.textContent?.includes('Step 2 grown'), null, { timeout: 10000 })
    .catch(() => fail('the row above never grew'));
  await page.waitForTimeout(150);
  const after = await inView();
  if (after.text !== seen.text || Math.abs(after.top - seen.top) > 2) {
    fail(`what the reader read moved when a row above it grew (${seen.text}@${seen.top} to ${after.text}@${after.top})`);
  }
  if (!(await page.locator('#jump').isVisible())) fail('no way back to the end while reading further up');
  const jumpBox = await page.locator('#jump').boundingBox();
  if (!jumpBox || jumpBox.width < 44 || jumpBox.height < 44) fail('the jump button is smaller than a finger');
  if ((await page.locator('#log time.stamp').count()) < 1) fail('a message with a time shows none');
  // The message the user sent is pinned over the view, and a tap goes back to it.
  if ((await page.locator('#pinned').innerText().catch(() => '')) !== 'Make it look like Vortex.') fail('the message sent is not pinned above the view');
  if (!(await page.locator('#pinned-more').isHidden())) fail('a one-line message offers more to show');
  await page.click('#pinned');
  await page.waitForTimeout(150);
  const sent = await page.evaluate(() => {
    const view = document.getElementById('scroll')?.getBoundingClientRect();
    const box = document.querySelector('#log > li.user')?.getBoundingClientRect();
    return Boolean(view && box && box.top >= view.top && box.bottom <= view.bottom);
  });
  if (!sent) fail('a tap on the pinned message did not go to it');
  if (!(await page.locator('#pinned').isHidden())) fail('the pinned message stays when nothing sent is above the view');
  await page.getByRole('button', { name: 'Jump to latest' }).click();
  await page.waitForTimeout(150);
  if ((await gap()) > 30) fail('the jump button did not take the reader to the end');
  // The next message pushes the pinned one up as it nears the top, and lets it back as it leaves.
  const handed = await page.evaluate(async () => {
    const log = document.getElementById('log');
    const scroll = document.getElementById('scroll');
    const pinned = document.getElementById('pinned-box');
    const first = log?.querySelector('li.user');
    if (!log || !scroll || !pinned || !first) return null;
    const second = first.cloneNode(true);
    if (!(second instanceof HTMLElement)) return null;
    second.id = 'second-user';
    first.after(second);
    const states = [];
    // Row top 20 px under the view's top: inside the header; then far below it.
    for (const under of [20, 400]) {
      scroll.scrollTop += second.getBoundingClientRect().top - scroll.getBoundingClientRect().top - under;
      scroll.dispatchEvent(new Event('scroll'));
      await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      states.push({ transform: pinned.style.transform, hidden: pinned.hidden });
    }
    second.remove();
    return { states };
  });
  const states = handed?.states;
  if (!states || !states[0].transform.startsWith('translateY(-') || states[1].transform !== '') {
    fail(`the pinned message does not give way to the next one (${JSON.stringify(states)})`);
  }

  // Back goes to the sessions, as the phone's own gesture does.
  await page.goBack();
  await page.waitForSelector('#home:not([hidden]) .card');
  if ((await page.locator('#chat').isVisible()) || !(await page.locator('#tabs').isVisible())) fail('going back did not show the sessions');
  // Coming back to a chat shows it at its end at once: no frame of only its first rows, no run from the top.
  await page.evaluate(() => {
    const seen = { fewest: Infinity, highest: 0, frames: 0 };
    Object.assign(window, { seen });
    const look = () => {
      const scroll = document.getElementById('scroll');
      const rows = document.querySelectorAll('#log > li').length;
      if (rows > 0 && scroll) {
        seen.frames++;
        seen.fewest = Math.min(seen.fewest, rows);
        seen.highest = Math.max(seen.highest, scroll.scrollHeight - scroll.scrollTop - scroll.clientHeight);
      }
      if (seen.frames < 90) requestAnimationFrame(look);
    };
    requestAnimationFrame(look);
  });
  await page.locator('.card', { hasText: 'Redesign the remote app' }).click();
  await page.waitForTimeout(1600);
  const back = await page.evaluate(() => /** @type {any} */ (window).seen);
  if (back.fewest < 25) fail(`coming back showed only the first rows of the chat (${back.fewest})`);
  if (back.highest > 30) fail(`coming back ran the chat from far up to its end (${back.highest} px)`);
  await page.goBack();
  await page.waitForSelector('#home:not([hidden]) .card');
  await page.click('#tab-accounts');
  await page.waitForSelector('#accounts:not([hidden]) .account');
  if ((await measure(page)).pageScrolls) fail('the accounts screen scrolls the page');
  const accountNames = await page.locator('#accounts .account .name').allInnerTexts();
  if (accountNames[0] !== 'me@example.com') fail(`the usual sign-in is not first (${accountNames})`);
  if (!(await page.locator('#accounts .account .limited').first().isVisible())) fail('an account at its limit does not say so');
  if ((await page.locator('#accounts .account .meter').count()) !== 3) fail('the accounts do not show their usage');
  await page.click('#tab-settings');
  await page.waitForSelector('#settings:not([hidden])');
  if ((await measure(page)).pageScrolls) fail('the settings screen scrolls the page');
  // A theme picked for a look is worn at once and kept.
  await page.locator('#themes-dark label', { hasText: 'Dracula' }).click();
  await page.waitForFunction(() => document.documentElement.style.getPropertyValue('--bg-dark') === '#282a36', null, { timeout: 3000 })
    .catch(() => fail('the theme picked is not worn'));
  await page.locator('#themes-dark label', { hasText: 'Same as Vortex' }).click();
  await page.waitForFunction(() => document.documentElement.style.getPropertyValue('--bg-dark') !== '#282a36', null, { timeout: 3000 })
    .catch(() => fail('going back to Vortex\'s theme does not take the picked one off'));
  await page.waitForFunction(() => (document.getElementById('notify-note')?.textContent ?? '').length > 20, null, { timeout: 5000 }).catch(() => fail('the notifications switch says nothing'));
  problems.push(...(await relayPush(page, name)));
  await page.click('#tab-home');
  problems.push(...(await limitFlow(page, name)));
  problems.push(...(await controlsFlow(page, name)));
  return problems;
}

/**
 * What the relay says to a phone about push: its key, and only a push
 * service's address is taken.
 * @param {import('playwright').Page} page
 * @param {string} name
 * @returns {Promise<string[]>}
 */
async function relayPush(page, name) {
  /** @type {string[]} */
  const problems = [];
  const answers = await page.evaluate(async () => {
    const room = JSON.parse(localStorage.getItem('vortex-remote-pairing') ?? '{}').room;
    const url = `/room/${room}/push`;
    const b64 = (/** @type {number} */ n) => btoa(String.fromCharCode(...crypto.getRandomValues(new Uint8Array(n)))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
    const put = (/** @type {object} */ body) => fetch(url, { method: 'PUT', body: JSON.stringify(body) }).then((r) => r.status);
    const keys = { p256dh: b64(65), auth: b64(16) };
    return {
      key: (await (await fetch(url)).json()).key?.length,
      evil: await put({ endpoint: 'https://evil.example/x', keys, kinds: ['ask'] }),
      good: await put({ endpoint: 'https://fcm.googleapis.com/fcm/send/x', keys, kinds: ['ask', 'done'] }),
      removed: await fetch(url, { method: 'DELETE' }).then((r) => r.status),
      other: await fetch(url, { method: 'POST' }).then((r) => r.status),
    };
  });
  if (answers.key !== 87) fail(problems, name, `the relay's push key is not a 65-byte point (${answers.key})`);
  if (answers.evil !== 400) fail(problems, name, `a subscription at a host that is no push service was taken (${answers.evil})`);
  if (answers.good !== 204) fail(problems, name, `a subscription at a push service was refused (${answers.good})`);
  if (answers.removed !== 204 || answers.other !== 405) fail(problems, name, 'the push route does not answer as it should');
  return problems;
}

/** @param {string[]} problems @param {string} name @param {string} what */
function fail(problems, name, what) {
  problems.push(`${name}: ${what}`);
}

/**
 * A session a usage limit stops says so above its composer and cannot send.
 * @param {import('playwright').Page} page
 * @param {string} name
 * @returns {Promise<string[]>}
 */
async function limitFlow(page, name) {
  /** @type {string[]} */
  const problems = [];
  await page.locator('.card', { hasText: 'Write the changelog' }).click();
  await page.waitForSelector('#limit:not([hidden])', { timeout: 8000 }).catch(() => problems.push(`${name}: a limit is not said above the composer`));
  await page.fill('#message', 'hello');
  if (!(await page.locator('#send').isDisabled())) problems.push(`${name}: a message can be sent while a limit stops it`);
  await page.fill('#message', '');
  await page.goBack();
  await page.waitForSelector('#home:not([hidden]) .card');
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
  // Opened for the first time, the chat holds the chips' place until Vortex says them: nothing moves when they come.
  const placeHeld = await page.evaluate(() => {
    const card = Array.from(document.querySelectorAll('.card')).find((one) => one.textContent?.includes('Fix the flaky'));
    if (!(card instanceof HTMLElement)) return null;
    card.click();
    return { skeletons: document.querySelectorAll('#chips .chip.skeleton').length, top: document.getElementById('composer')?.getBoundingClientRect().top ?? NaN, chips: document.getElementById('chips')?.getBoundingClientRect().height ?? NaN };
  });
  if (!placeHeld?.skeletons) fail('a chat opened for the first time does not hold the chips\' place');
  // Opening it asks again, and the request opens its sheet since none is open.
  await page.waitForSelector('#permission-sheet[open]', { timeout: 8000 });
  await page.click('[data-close="permission-sheet"]');
  await page.waitForSelector('#chips:not([hidden]) .chip:not(.skeleton)', { timeout: 8000 });
  const real = await page.evaluate(() => ({ top: document.getElementById('composer')?.getBoundingClientRect().top ?? NaN, chips: document.getElementById('chips')?.getBoundingClientRect().height ?? NaN }));
  if (placeHeld && (Math.abs(real.chips - placeHeld.chips) > 0.5 || Math.abs(real.top - placeHeld.top) > 0.5)) {
    fail(`the chips moved the composer when they came (${placeHeld.chips} to ${real.chips} px high)`);
  }
  // Pictures are asked for when their row is near the screen, come in pieces, and open full size.
  await page.waitForFunction(
    () => Array.from(document.querySelectorAll('.picture img')).filter((img) => img instanceof HTMLImageElement && img.naturalWidth > 0).length === 2,
    null,
    { timeout: 10000 },
  ).catch(() => fail('the pictures of a row did not show (one of a single piece, one of several)'));
  await page.locator('.picture', { hasText: 'Too large' }).waitFor({ timeout: 3000 }).catch(() => fail('a picture too big is not said to be'));
  await page.locator('.picture img').first().click();
  await page.waitForSelector('#picture-sheet[open] img', { timeout: 3000 }).catch(() => fail('a picture does not open in full'));
  await page.click('[data-close="picture-sheet"]');
  // A subagent is a row that opens to its steps and report.
  await page.locator('.row.subagent .tool-line').click({ timeout: 3000 }).catch(() => fail('no subagent row'));
  await page.waitForSelector('#detail-sheet[open]', { timeout: 3000 }).catch(() => fail('a subagent row does not open'));
  if (!(await text('#detail-body')).includes('Report:')) fail('a subagent row does not show its report');
  await page.click('[data-close="detail-sheet"]');
  // The usage chip says the plan's windows by their lengths, and opens every meter.
  const usage = page.locator('#usage-chip', { hasText: '5h 42% 7d 12%' });
  if ((await usage.getAttribute('aria-label')) !== 'Usage: Session 42%, Weekly 12%') fail('the usage chip does not name its windows to a screen reader');
  if (!(await usage.isVisible())) fail('no usage chip');
  await usage.click();
  await page.waitForSelector('#usage-sheet[open]', { timeout: 3000 }).catch(() => fail('the usage chip does not open its sheet'));
  if ((await page.locator('#usage-sheet .meter').count()) !== 5 || (await page.locator('#usage-sheet [role="meter"]').count()) !== 3) {
    fail('the usage sheet does not show the meters');
  }
  await page.click('[data-close="usage-sheet"]');
  // The subagents have a chip of their own, not a place behind the usage.
  // The end of the row is what the session does, as on the desktop, each chip its icon and its words.
  const endChips = await page.evaluate(() => Array.from(document.querySelectorAll('#chips-end .chip:not([hidden])')).map((chip) => chip.textContent?.trim()));
  if (endChips.join(' ') !== '0/1 2 main 25%') fail(`the chips at the end say ${JSON.stringify(endChips)}`);
  const bare = await page.evaluate(() => Array.from(document.querySelectorAll('#chips-end .chip:not([hidden])')).filter((chip) => !chip.querySelector('.icon') || !chip.textContent?.trim()).length);
  if (bare) fail('a chip at the end has no icon or no words');
  // The settings are their icons alone, named for a screen reader, so the whole row is one line.
  const settings = await page.evaluate(() => Array.from(document.querySelectorAll('#chips .chip')).map((chip) => ({ icon: Boolean(chip.querySelector('.icon')), words: chip.textContent?.trim() ?? '', label: chip.getAttribute('aria-label') ?? '' })));
  if (settings.length !== 4 || settings.some((one) => !one.icon || one.words || !one.label.includes(': '))) fail(`the settings chips are not named icons: ${JSON.stringify(settings)}`);
  const rowLines = await page.evaluate(() => {
    const tops = new Set(Array.from(document.querySelectorAll('#chip-row .chip:not([hidden])')).map((chip) => Math.round(chip.getBoundingClientRect().top)));
    return tops.size;
  });
  if (rowLines !== 1) fail(`the chips take ${rowLines} lines`);
  await page.locator('#agents-chip').click({ timeout: 3000 }).catch(() => fail('no subagents chip'));
  await page.waitForSelector('#details-sheet[open]', { timeout: 3000 }).catch(() => fail('the subagents chip does not open its sheet'));
  if (!(await text('#details-body')).includes('0 running of 1')) fail('the details sheet does not show the subagents');
  await page.click('[data-close="details-sheet"]');
  // A thought is a row; one with a summary opens it, one without is only a line.
  await page.locator('.row.thought .tool-line').first().click({ timeout: 3000 }).catch(() => fail('a thought with a summary does not open'));
  await page.waitForSelector('#detail-sheet[open]', { timeout: 3000 }).catch(() => fail('a thought does not open its summary'));
  if (!(await text('#detail-body')).includes('Checking the watcher first.')) fail('a thought does not show its summary');
  if ((await text('#detail-status')) !== '') fail('a thought is given an outcome');
  await page.click('[data-close="detail-sheet"]');
  if ((await page.locator('.row.thought').count()) !== 2) fail('the thoughts are not both listed');
  // A "/" opens the agent's commands over the composer, as on the desktop; a capital the keyboard put in still finds them, and a tap writes the name as offered.
  await page.fill('#message', '/Go');
  await page.locator('#commands .command', { hasText: '/goal' }).waitFor({ timeout: 3000 }).catch(() => fail('no command menu for "/Go"'));
  if ((await page.locator('#commands .command').count()) !== 1) fail('the command menu lists what does not match');
  await page.locator('#commands .command').click();
  if ((await page.inputValue('#message')) !== '/goal ' || !(await page.locator('#commands').isHidden())) fail('picking a command does not complete it');
  // The usage is the phone's own sheet, as the desktop opens its panel: nothing is sent.
  await page.fill('#message', '/usage');
  await page.click('#send');
  await page.waitForSelector('#usage-sheet[open]', { timeout: 3000 }).catch(() => fail('"/usage" does not open the usage sheet'));
  if ((await page.inputValue('#message')) !== '') fail('"/usage" stays in the composer');
  await page.click('[data-close="usage-sheet"]');
  // Each chip opens a sheet of its own: the account chip shows the accounts, and no models.
  await page.locator('#chips .chip:has(use[href$="#user-round"])').click();
  await page.waitForSelector('#controls-sheet[open]');
  const accountSheet = await page.evaluate(() => ({
    title: document.getElementById('controls-sheet-title')?.textContent,
    accounts: document.querySelectorAll('#controls-sheet input[name="account"]').length,
    models: document.querySelectorAll('#controls-sheet input[name="model"]').length,
  }));
  if (accountSheet.title !== 'Account' || !accountSheet.accounts || accountSheet.models) fail(`the account chip opened ${JSON.stringify(accountSheet)}`);
  await page.click('[data-close="controls-sheet"]');
  await page.locator('#chips .chip:has(use[href$="#sparkles"])').click();
  await page.waitForSelector('#controls-sheet[open]');
  if ((await text('#controls-sheet-title')) !== 'Model' || (await page.locator('#controls-sheet input[name="account"]').count())) fail('the model chip does not open the models alone');
  await page.locator('#controls-sheet label.option', { hasText: 'Sonnet 5.5' }).click();
  const modelNamed = () => page.locator('#chips .chip:has(use[href$="#sparkles"])').getAttribute('aria-label');
  await page.waitForFunction(() => document.querySelector('#chips .chip:has(use[href$="#sparkles"])')?.getAttribute('aria-label')?.includes('Sonnet'), null, { timeout: 5000 });
  if (!(await modelNamed())?.includes('Sonnet')) fail('the model chip does not name the model chosen');
  await page.click('[data-close="controls-sheet"]');
  // The turn runs three seconds after watching; the account may not change then.
  await page.waitForSelector('#stop:not([hidden])', { timeout: 8000 });
  const stopBox = await page.locator('#stop').boundingBox();
  if (!stopBox || stopBox.width < 44 || stopBox.height < 44) fail('the Stop button is smaller than a finger');
  // While the turn runs the timeline ends in Vortex's own words for it, and it is seen, not announced.
  if ((await text('#working-text')) !== 'Crafting\u2026' || !(await page.locator('#working').isVisible())) fail('no working row while the turn runs');
  if ((await page.locator('#working').getAttribute('aria-hidden')) !== 'true') fail('the working row would be announced every turn');
  if (await page.locator('#log #working, #log .working').count()) fail('the working row is inside the live log');
  // The turn's time runs on the phone's own clock, from when Vortex says it began, and the thought under way counts on.
  const clockAt = await text('#working-clock');
  if (!/^1m \d+s$/.test(clockAt)) fail(`the working row does not count the turn's time (${clockAt})`);
  await page.waitForFunction((before) => document.getElementById('working-clock')?.textContent !== before, clockAt, { timeout: 3000 })
    .catch(() => fail('the working row\'s clock does not tick'));
  await page.locator('.row.thought', { hasText: '~380 tokens' }).waitFor({ timeout: 4000 })
    .catch(() => fail('a thought under way does not count its tokens on the phone'));

  // New meters change the usage chip's words in place; the settings chips are not drawn again.
  await page.locator('#usage-chip').evaluate((element) => element.setAttribute('data-seen', ''));
  await page.waitForFunction(() => document.querySelector('#usage-chip[data-seen] .long')?.textContent === '5h 42% 7d 13%', null, { timeout: 8000 })
    .catch(() => fail('new meters did not change the usage chip in place'));
  await page.locator('#chips .chip:has(use[href$="#user-round"])').click();
  await page.waitForSelector('#controls-sheet[open]');
  await page.locator('#controls-sheet label.option', { hasText: 'work@example.com' }).click();
  await page.waitForSelector('#toast:not([hidden])', { timeout: 5000 });
  if (!(await modelNamed())?.includes('Sonnet') || (await page.locator('#controls-sheet input[name="account"]:checked').getAttribute('value')) !== 'me') {
    fail('a refused choice was not given back');
  }
  await page.click('[data-close="controls-sheet"]');
  await page.click('#stop');
  await page.waitForFunction(() => document.getElementById('stop')?.hidden === true, null, { timeout: 5000 });
  if (await page.locator('#working').isVisible()) fail('the working row stays after the turn was stopped');
  if (await text('#working-clock')) fail('the clock keeps counting after the turn was stopped');
  // The agent asks questions while no sheet is open: the sheet opens, and cannot be sent half answered.
  await page.waitForSelector('#questions-sheet[open]', { timeout: 10000 });
  if (!(await page.locator('#send-answers').isDisabled())) fail('questions can be sent unanswered');
  await page.locator('#questions-sheet label.option', { hasText: 'vitest' }).click();
  await page.locator('#questions-sheet label.option', { hasText: 'Types' }).click();
  await page.locator('#questions-sheet label.option', { hasText: 'Lint' }).click();
  if (await page.locator('#send-answers').isDisabled()) fail('answered questions cannot be sent');
  await page.click('#send-answers');
  await page.waitForFunction(() => !document.getElementById('questions-sheet')?.open, null, { timeout: 5000 });
  // The subagents chip lists them and opens the whole of one; closing it goes back to the list.
  await page.locator('#agents-chip').click({ timeout: 3000 }).catch(() => fail('no subagents chip'));
  await page.locator('#details-sheet .pick').first().click({ timeout: 3000 }).catch(() => fail('the subagents sheet lists no subagent'));
  await page.waitForFunction(() => document.getElementById('detail-body')?.textContent?.includes('2. Said:'), null, { timeout: 4000 })
    .catch(() => fail('a subagent does not open to everything it did'));
  await page.click('[data-close="detail-sheet"]');
  await page.waitForSelector('#details-sheet[open]', { timeout: 3000 }).catch(() => fail('closing a subagent does not go back to the subagents'));
  await page.click('[data-close="details-sheet"]');
  await shot(page, 'chips');
  // The processes chip lists every process, a child under its parent, and a tap shows one whole.
  await page.locator('#processes-chip').click({ timeout: 3000 }).catch(() => fail('no processes chip'));
  await page.waitForSelector('#details-sheet[open] .proc', { timeout: 4000 }).catch(() => fail('the processes sheet lists no process'));
  const procs = await page.evaluate(() => Array.from(document.querySelectorAll('#details-sheet .proc')).map((row) => ({ name: row.querySelector('.proc-name')?.textContent, indent: getComputedStyle(row).paddingInlineStart })));
  if (procs.length !== 2 || procs[0].name !== 'claude' || procs[1].name !== 'cargo' || parseFloat(procs[1].indent) <= parseFloat(procs[0].indent)) fail(`the processes are not listed under their parents (${JSON.stringify(procs)})`);
  if (!(await text('#details-sheet .proc-cwd .tail')).startsWith('…/work/vortex')) fail('a process does not say where it runs in short');
  await shot(page, 'processes');
  await page.locator('#details-sheet .proc-head').nth(1).click();
  await shot(page, 'process-open');
  await page.locator('#details-sheet .proc-head').first().click();
  if (!(await page.locator('#details-sheet .proc-cwd .whole').first().isVisible())) fail('a tapped process does not show its folder whole');
  await page.click('[data-close="details-sheet"]');
  // The Git chip says the branch and lists the commits; one opens to its changes, coloured as a diff.
  await page.locator('#git-chip').click({ timeout: 3000 }).catch(() => fail('no Git chip'));
  await page.waitForSelector('#details-sheet[open] .commit', { timeout: 4000 }).catch(() => fail('the Git sheet lists no commits'));
  if (!(await text('#details-body')).includes('2 changed files')) fail('the Git sheet does not say what changed');
  await shot(page, 'git');
  await page.locator('#details-sheet .commit').first().click();
  await page.waitForFunction(() => document.querySelector('#detail-body .diff-line.add')?.textContent?.includes('let patched'), null, { timeout: 4000 })
    .catch(() => fail('a commit does not open to its changes'));
  if ((await text('#detail-title')) !== 'Fix the flaky watcher test') fail('a commit page loses its subject');
  await shot(page, 'commit');
  await page.click('[data-close="detail-sheet"]');
  await page.waitForSelector('#details-sheet[open] .commit', { timeout: 3000 }).catch(() => fail('closing a commit does not go back to the commits'));
  await page.click('[data-close="details-sheet"]');
  // Two messages of the user, scrolled past a few pixels at a time as a finger would. The pinned message is drawn as a message is,
  // and takes over a message's own box once that box is under it: no text shows twice, and nothing jumps.
  const frames = await page.evaluate(async () => {
    const scroll = document.getElementById('scroll');
    const pinned = document.getElementById('pinned-box');
    const users = Array.from(document.querySelectorAll('#log > li.user'));
    const [first, second] = users.map((row) => row.querySelector('.box'));
    if (!scroll || !pinned || !first || !second) return [];
    const view = scroll.getBoundingClientRect().top;
    const start = scroll.scrollTop + second.getBoundingClientRect().top - view;
    const look = (/** @type {Element} */ element) => { const style = getComputedStyle(element); return [style.backgroundColor, style.borderTopColor, style.borderRadius, style.boxShadow].join('|'); };
    const out = [];
    for (let under = 200; under >= -140; under -= 3) {
      scroll.scrollTop = start - under;
      scroll.dispatchEvent(new Event('scroll'));
      await new Promise((done) => requestAnimationFrame(done));
      const seen = pinned.getBoundingClientRect();
      const shown = !(pinned.style.visibility === 'hidden' || pinned.hidden);
      out.push({
        under, text: shown ? (document.getElementById('pinned')?.textContent ?? '') : '', top: seen.top - view, bottom: seen.bottom - view,
        first: first.getBoundingClientRect().bottom - view, nextTop: second.getBoundingClientRect().top - view, nextBottom: second.getBoundingClientRect().bottom - view,
        alike: look(pinned) === look(second),
      });
    }
    return out;
  });
  const mine = frames.filter((frame) => frame.text.startsWith('The watch'));
  const next = frames.filter((frame) => frame.text.startsWith('Here is'));
  if (!frames.some((frame) => frame.alike)) fail('the pinned message is not drawn as a message is');
  if (mine.some((frame) => frame.bottom > frame.nextTop + 1)) fail('the pinned message overlaps the next message as it nears');
  if (!mine.some((frame) => frame.nextTop > 0 && Math.abs(frame.bottom - frame.nextTop) <= 1)) fail('the pinned message is not pushed up by the next message');
  if (mine.some((frame) => frame.first > frame.bottom + 1)) fail('the first message shows twice: pinned, and its own box below');
  if (next.some((frame) => frame.nextBottom > frame.bottom + 1)) fail('the next message shows twice: pinned, and its own box below');
  if (next.length === 0 || Math.abs(next[0].bottom - next[0].nextBottom) > 3) fail(`the next message is not pinned where its own box was (${next[0]?.bottom} against ${next[0]?.nextBottom})`);
  let leap = 0;
  for (let i = 1; i < frames.length; i += 1) {
    const [was, now] = [frames[i - 1], frames[i]];
    if (was.text && was.text === now.text) leap = Math.max(leap, Math.abs(now.top - was.top));
  }
  if (leap > 4) fail(`the pinned message leaps ${leap} px in one 3 px step of scrolling`);
  if (process.env.DUMP_PINNED) console.log(frames.map((f) => `${f.under}:${f.text.slice(0, 1) || '-'}:${Math.round(f.top)}/${Math.round(f.bottom)}/${Math.round(f.nextTop)}-${Math.round(f.nextBottom)}`).join(' '));
  // A sheet with two heights opens at the middle, goes up to the top and stays there, comes back, and closes from the middle.
  const sheetHeight = () => page.evaluate(() => document.getElementById('detail-sheet')?.getBoundingClientRect().height ?? 0);
  const viewport = await page.evaluate(() => window.innerHeight);
  /** Holds the grip and moves it `by` px (up is negative) in steps, as a finger does. */
  const dragGrip = async (/** @type {number} */ by) => {
    const grip = await page.locator('#detail-sheet .grip').boundingBox();
    if (!grip) return fail('the sheet has no grip');
    const x = grip.x + grip.width / 2;
    const y = grip.y + grip.height / 2;
    await page.mouse.move(x, y);
    await page.mouse.down();
    for (let step = 1; step <= 12; step += 1) {
      await page.mouse.move(x, y + (by * step) / 12);
      await page.waitForTimeout(20);
    }
    await page.waitForTimeout(150);
    await page.mouse.up();
    await page.waitForTimeout(450);
  };
  const openBash = async () => {
    await page.locator('.row .tool-line', { hasText: 'Bash' }).first().click({ timeout: 3000 }).catch(() => fail('the Bash row does not open'));
    await page.waitForSelector('#detail-sheet[open]', { timeout: 3000 });
    await page.waitForTimeout(450);
  };
  await openBash();
  const middle = await sheetHeight();
  if (middle < viewport * 0.4 || middle > viewport * 0.62) fail(`a sheet with two heights does not open at the middle (${middle} of ${viewport})`);
  await dragGrip(-320);
  const top = await sheetHeight();
  if (top < viewport * 0.85 || top > viewport) fail(`pulled up, the sheet does not stay near the top (${top} of ${viewport})`);
  await page.waitForTimeout(400);
  if (Math.abs((await sheetHeight()) - top) > 1) fail('the sheet at the top does not stay there');
  await dragGrip(240);
  if (Math.abs((await sheetHeight()) - middle) > 2) fail(`pulled down from the top, the sheet does not come back to the middle (${await sheetHeight()} of ${middle})`);
  await dragGrip(280);
  if (await page.locator('#detail-sheet[open]').count()) fail('pulled down from the middle, the sheet does not close');
  await openBash();
  if (Math.abs((await sheetHeight()) - middle) > 2) fail('a sheet opened again does not start at the middle');
  await page.evaluate(() => { const sheet = document.getElementById('detail-sheet'); if (sheet) sheet.scrollTop = 60; });
  await page.waitForTimeout(600);
  if ((await sheetHeight()) < viewport * 0.85) fail('scrolling the content does not take the sheet up');
  // Brought down to the middle with the content scrolled, the sheet stays there when it scrolls on.
  await page.evaluate(() => { const sheet = document.getElementById('detail-sheet'); if (sheet) sheet.scrollTop = 300; });
  await page.waitForTimeout(300);
  await dragGrip(240);
  if (Math.abs((await sheetHeight()) - middle) > 2) fail('a scrolled sheet pulled down does not come to the middle');
  await page.evaluate(() => { const sheet = document.getElementById('detail-sheet'); if (sheet) sheet.scrollTop += 40; });
  await page.waitForTimeout(600);
  if (Math.abs((await sheetHeight()) - middle) > 2) fail('a sheet at the middle goes back up when its scrolled content scrolls on');
  // Closed at the top and scrolled, the next opening is at the middle and at the start of its content.
  await page.evaluate(() => { const sheet = document.getElementById('detail-sheet'); if (sheet) sheet.scrollTop = 300; });
  await page.waitForTimeout(600);
  await page.click('[data-close="detail-sheet"]');
  await page.waitForFunction(() => !document.getElementById('detail-sheet')?.open, null, { timeout: 3000 });
  await page.waitForTimeout(400);
  await openBash();
  await page.waitForTimeout(500);
  const reopened = await page.evaluate(() => ({ top: document.getElementById('detail-sheet')?.scrollTop ?? -1, height: document.getElementById('detail-sheet')?.getBoundingClientRect().height ?? 0 }));
  if (reopened.top !== 0 || Math.abs(reopened.height - middle) > 2) fail(`a sheet opened again keeps the last opening's place (${reopened.top}, ${reopened.height} of ${middle})`);
  await page.click('[data-close="detail-sheet"]');
  // A new session is asked for from a sheet over a sheet, and followed once it appears.
  await page.click('#back');
  await page.waitForSelector('#home:not([hidden])');
  await page.locator('.project button[aria-label^="New session in vortex"]').first().click();
  await page.waitForSelector('#new-sheet[open]');
  if ((await page.locator('dialog[open]').count()) !== 1) fail('the new session sheet opened over another sheet');
  await page.locator('#new-sheet label.option', { hasText: 'Default account' }).click();
  await page.click('#start-session');
  await page.waitForFunction(() => document.getElementById('title')?.textContent === 'New session', null, { timeout: 5000 });
  // A chat with no account named still has the way to another account.
  await page.click('#back');
  await page.waitForSelector('#home:not([hidden]) .card');
  await page.locator('.card', { hasText: 'Write the changelog' }).click();
  await page.locator('#chips .chip[aria-label="Account: Default account"]').click({ timeout: 5000 }).catch(() => fail('a chat with no account named has no account chip'));
  if (await page.locator('#controls-sheet[open] input[name="account"]').count() < 2) fail('the settings of such a chat do not offer the accounts');
  // Another harness's account is offered too: choosing it asks first, then continues the chat there.
  const offered = await page.locator('#controls-sheet legend', { hasText: 'Continue in Codex' }).count();
  if (!offered) fail('a Claude chat is not offered Codex to continue in');
  page.once('dialog', (dialog) => dialog.accept());
  await page.locator('#controls-sheet label.option', { hasText: 'Default sign-in' }).first().click().catch(() => fail('Codex cannot be picked from a Claude chat'));
  await page.waitForFunction(() => !document.getElementById('controls-sheet')?.open, null, { timeout: 3000 }).catch(() => fail('the sheet stays open after continuing in another harness'));
  await page.locator('#chips .chip[aria-label="Account: Default account"]').first().click({ timeout: 4000 }).catch(() => fail('the chat does not keep its chips after continuing elsewhere'));
  if (!(await page.locator('#controls-sheet legend', { hasText: 'Continue in Claude Code' }).count())) fail('after continuing in Codex the way back to Claude Code is not offered');
  await page.click('[data-close="controls-sheet"]').catch(() => {});
  // Files go with a message: one of text and a picture, in pieces Vortex puts together again.
  await page.setInputFiles('#attach-input', [
    { name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from('hello world') },
    { name: 'big.bin', mimeType: 'application/octet-stream', buffer: Buffer.alloc(300 * 1024, 7) },
  ]);
  await page.waitForFunction(() => document.querySelectorAll('#attachments .attachment').length === 2, null, { timeout: 5000 })
    .catch(() => fail('the files attached are not shown'));
  if (await page.locator('#send').isDisabled()) fail('files alone cannot be sent');
  await page.click('#send');
  await page.locator('#log .row.user', { hasText: 'Files: notes.txt (11 B), big.bin (307200 B)' }).waitFor({ timeout: 10000 })
    .catch(() => fail('the files did not reach Vortex whole'));
  if (!(await page.locator('#attachments').isHidden())) fail('the files stay attached after sending');
  const after = await measure(page);
  if (after.pageScrolls) fail('the page scrolls after the sheets');
  // A chat opened again shows its settings at once, before Vortex says them again.
  await page.click('#back');
  await page.waitForSelector('#home:not([hidden]) .card');
  const chipsAtOnce = await page.evaluate(() => {
    const card = Array.from(document.querySelectorAll('.card')).find((one) => one.textContent?.includes('Fix the flaky'));
    if (!(card instanceof HTMLElement)) return false;
    card.click();
    return !document.getElementById('chip-row')?.hidden && document.querySelectorAll('#chips .chip').length > 0;
  });
  if (!chipsAtOnce) fail('the settings chips came after the chat opened again');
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
