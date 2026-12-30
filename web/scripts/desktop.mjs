// A stand-in for Vortex, for trying the phone app against a relay from
// `npm run dev`: it makes a pairing, prints the link, and sends Vortex's own
// light and dark themes, sample sessions with every kind of row, and a
// permission request to the phone that opens it.
//
//   node scripts/desktop.mjs [http://localhost:8787] [--invite]
// With --invite it prints an invitation's link instead, and pairs the phone that uses it.
import { webcrypto } from 'node:crypto';
import { crc32, deflateSync } from 'node:zlib';
import { Channel, fromBase64Url } from '../public/channel.js';
import { pairCode } from '../public/invite.js';

const origin = process.argv[2] ?? 'http://localhost:8787';
const url64 = (/** @type {Uint8Array} */ bytes) => Buffer.from(bytes).toString('base64url');
let room = url64(webcrypto.getRandomValues(new Uint8Array(16)));
let secret = webcrypto.getRandomValues(new Uint8Array(32));

/**
 * What Vortex does with an invitation: waits in its room for a phone's
 * request, shows who asks and the six digits, allows it at once and hands the
 * phone a pairing of its own, sealed to that request.
 */
async function invitation() {
  const inviteRoom = url64(webcrypto.getRandomValues(new Uint8Array(16)));
  const inviteSecret = webcrypto.getRandomValues(new Uint8Array(32));
  const invited = await Channel.create(inviteSecret, 'desktop', undefined, true);
  console.log(`${origin}/#v=2&i=${inviteRoom}&k=${url64(inviteSecret)}`);
  const ws = new WebSocket(`${origin.replace('http', 'ws')}/room/${inviteRoom}?role=desktop`);
  ws.binaryType = 'arraybuffer';
  return new Promise((resolve) => {
    ws.addEventListener('message', async (event) => {
      if (typeof event.data === 'string') return;
      const claim = JSON.parse(new TextDecoder().decode(await invited.open(new Uint8Array(event.data))));
      if (claim.type !== 'pair_claim') return;
      const nonce = fromBase64Url(claim.nonce);
      console.error(`${claim.name} asks to pair; the code is ${await pairCode(inviteSecret, nonce)}`);
      const next = { room: url64(webcrypto.getRandomValues(new Uint8Array(16))), secret: webcrypto.getRandomValues(new Uint8Array(32)) };
      const sealed = await sealGrant(inviteSecret, nonce, { room: next.room, key: url64(next.secret) });
      ws.send(await invited.seal(new TextEncoder().encode(JSON.stringify({ type: 'pair_grant', sealed }))));
      setTimeout(() => ws.close(), 300);
      resolve(next);
    });
  });
}

/** The pairing sealed for the request that carried `nonce`, as invite.rs seals it. */
async function sealGrant(inviteSecret, nonce, pairing) {
  const base = await webcrypto.subtle.importKey('raw', inviteSecret, 'HKDF', false, ['deriveKey']);
  const key = await webcrypto.subtle.deriveKey({ name: 'HKDF', hash: 'SHA-256', salt: nonce, info: new TextEncoder().encode('vortex-remote v1 pair grant') }, base, { name: 'AES-GCM', length: 256 }, false, ['encrypt']);
  const iv = webcrypto.getRandomValues(new Uint8Array(12));
  const sealed = new Uint8Array(await webcrypto.subtle.encrypt({ name: 'AES-GCM', iv }, key, new TextEncoder().encode(JSON.stringify(pairing))));
  return url64(Buffer.concat([iv, sealed]));
}

if (process.argv.includes('--invite')) {
  ({ room, secret } = await invitation());
} else {
  console.log(`${origin}/#v=1&room=${room}&key=${url64(secret)}`);
}
const channel = await Channel.create(secret, 'desktop');

// assets/themes/vortex.json, as the desktop sends it.
const dark = { background: '#1f1f1f', surface: '#181818', text: '#cccccc', muted: '#9d9d9d', border: '#3c3c3c', accent: '#d97757', on_accent: '#ffffff', danger: '#f87171', success: '#4ade80', fill: '#2b2b2b', field: '#4b4b4b' };
const light = { background: '#ffffff', surface: '#f8f8f8', text: '#3b3b3b', muted: '#767676', border: '#d4d4d4', accent: '#c96442', on_accent: '#ffffff', danger: '#ef4444', success: '#22c55e', fill: '#f2f2f2', field: '#bdbdbd' };

const sessions = [
  { id: 'c1', title: 'Fix the flaky watcher test that only fails when the machine has no file events', project: 'vortex', status: 'asking', harness: 'Claude Code', model: 'Opus 5.5', account: 'me@example.com' },
  { id: 'c2', title: 'Redesign the remote app', project: 'vortex-with-a-rather-long-project-name', status: 'running', harness: 'Codex', model: 'GPT-5', account: '' },
  { id: 'c3', title: 'Write the changelog', project: 'notes', status: 'idle', harness: 'Claude Code', model: 'Sonnet 5.5', account: 'me@example.com' },
  { id: 'c4', title: 'Add a retry button to the phone app', project: 'vortex', status: 'idle', harness: 'Claude Code', model: 'Sonnet 5.5', account: 'me@example.com' },
  { id: 'c5', title: 'Why does the relay close idle sockets?', project: 'vortex', status: 'running', harness: 'Codex', model: 'GPT-5', account: '' },
  { id: 'c6', title: 'Release notes for 1.5', project: 'notes', status: 'idle', harness: 'Codex', model: 'GPT-5', account: '' },
];

/** A PNG of `w` by `h`, `noisy` for one that does not compress, so it is more than one piece. */
function png(w, h, noisy) {
  const rows = Buffer.alloc((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w * 3; x++) rows[y * (w * 3 + 1) + 1 + x] = noisy ? Math.floor(Math.random() * 256) : 90 + (x % 3) * 40;
  }
  const chunk = (type, data) => {
    const length = Buffer.alloc(4);
    length.writeUInt32BE(data.length);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32(Buffer.concat([Buffer.from(type), data])));
    return Buffer.concat([length, Buffer.from(type), data, crc]);
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(w, 0);
  head.writeUInt32BE(h, 4);
  head.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', head), chunk('IDAT', deflateSync(rows)), chunk('IEND', Buffer.alloc(0))]);
}
const small = png(64, 48, false);
const large = png(400, 300, true);
const pictureData = { 'c1/9/0': small, 'c1/9/1': large };
/** The size of a piece the desktop sends, as Vortex does. */
const PIECE = 96 * 1024;

const long = Array.from({ length: 16 }, (_, i) => `    let line_${i} = ${i};`).join('\n');
/** @type {Record<string, object[]>} */
const entries = {
  c1: [
    { id: 1, kind: 'user', at: Date.now() - 3 * 86_400_000, text: 'The watch test fails on CI. Can you look at why, and fix it without changing the timeout?' },
    { id: 2, kind: 'agent', at: Date.now() - 3 * 86_400_000, text: "I'll start by reading the test.\n\n- It waits **five seconds** for an event\n- On this machine the event never comes\n\nThe assertion is:\n\n```rust\nassert!(receiver.recv_timeout(Duration::from_secs(5)).is_ok());\n```\n\nSee [the notify docs](https://docs.rs/notify) and `watch.rs`." },
    { id: 12, kind: 'thought', text: 'Thought for 4.2s \u00b7 ~310 tokens', detail: 'Checking the watcher first.\nThe test waits five seconds for an event that never comes here.' },
    { id: 3, kind: 'tool', status: 'ok', text: 'Read', detail: 'crates/vortex-settings/src/watch.rs\n\nResult:\nuse std::time::Duration;\n…' },
    { id: 4, kind: 'tool', status: 'error', text: 'Bash', detail: 'cargo test -p vortex-settings\n\nError:\ntest watch::tests::case_1 ... ok\ntest watch::tests::case_2 ... ok\ntest watch::tests::case_3 ... ok\ntest watch::tests::case_4 ... ok\ntest watch::tests::case_5 ... ok\ntest watch::tests::case_6 ... ok\ntest watch::tests::case_7 ... ok\ntest watch::tests::case_8 ... ok\ntest watch::tests::case_9 ... ok\ntest watch::tests::case_10 ... ok\ntest watch::tests::case_11 ... ok\ntest watch::tests::case_12 ... ok\ntest watch::tests::case_13 ... ok\ntest watch::tests::case_14 ... ok\ntest watch::tests::case_15 ... ok\ntest watch::tests::case_16 ... ok\ntest watch::tests::case_17 ... ok\ntest watch::tests::case_18 ... ok\ntest watch::tests::case_19 ... ok\ntest watch::tests::case_20 ... ok\ntest watch::tests::case_21 ... ok\ntest watch::tests::case_22 ... ok\ntest watch::tests::case_23 ... ok\ntest watch::tests::case_24 ... ok\ntest watch::tests::case_25 ... ok\ntest watch::tests::case_26 ... ok\ntest watch::tests::case_27 ... ok\ntest watch::tests::case_28 ... ok\ntest watch::tests::case_29 ... ok\ntest watch::tests::case_30 ... ok\ntest watch::tests::case_31 ... ok\ntest watch::tests::case_32 ... ok\ntest watch::tests::case_33 ... ok\ntest watch::tests::case_34 ... ok\ntest watch::tests::case_35 ... ok\ntest watch::tests::case_36 ... ok\ntest watch::tests::case_37 ... ok\ntest watch::tests::case_38 ... ok\ntest watch::tests::case_39 ... ok\ntest watch::tests::case_40 ... ok\ntest watch::tests::reports_changes ... FAILED' },
    { id: 5, kind: 'agent', text: `Here is the fix:\n\n\`\`\`rust\nfn watch() {\n${long}\n}\n\`\`\`` },
    { id: 13, kind: 'thought', text: 'Thinking \u00b7 ~214 tokens' },
    { id: 6, kind: 'tool', status: 'pending', text: 'Edit', detail: 'crates/vortex-settings/src/watch.rs' },
    { id: 7, kind: 'notice', text: 'Interrupted' },
    { id: 10, kind: 'subagent', status: 'ok', text: 'Agent: Find where the watcher starts', detail: 'Done · 3 tools · 12.4k tokens · 8.2s\nExplore · Haiku 5.5\n\nReport:\nIt starts in watch.rs.\n\nSteps:\n• Read watch.rs\n• Search notify::Watcher' },
    { id: 8, kind: 'notice', status: 'error', text: 'The agent stopped: usage limit reached' },
    { id: 9, kind: 'user', text: 'Here is how it looks', pictures: [
      { media_type: 'image/png', bytes: small.length },
      { media_type: 'image/png', bytes: large.length },
      { media_type: 'image/png', bytes: 4 * 1024 * 1024 },
    ] },
  ],
  // Enough rows to scroll, then a message that grows for about thirteen seconds.
  c2: [
    { id: 1, kind: 'user', at: Date.now() - 90_000, text: 'Make it look like Vortex.' },
    ...Array.from({ length: 24 }, (_, i) => ({ id: 10 + i, kind: i % 3 === 0 ? 'agent' : 'notice', text: `Step ${i + 1}: ${'a line of what was done '.repeat(1 + (i % 4))}` })),
    { id: 2, kind: 'agent', text: 'On it.' },
  ],
  c3: [],
};
// What Vortex offers for a session, as `controls` carries it.
const controls = {
  type: 'controls', session: 'c1', harness: 'claude', model: 'opus', effort: 'high', mode: 'Default', account: 'me', running: false,
  models: [
    { id: 'opus', name: 'Opus 5.5', description: 'The most capable', efforts: [{ id: 'low', name: 'Low' }, { id: 'high', name: 'High' }, { id: 'max', name: 'Max' }] },
    { id: 'sonnet', name: 'Sonnet 5.5', description: 'Fast and capable', efforts: [{ id: 'low', name: 'Low' }, { id: 'high', name: 'High' }] },
    { id: 'haiku', name: 'Haiku 5.5', description: 'The quickest', efforts: [] },
  ],
  modes: [
    { id: 'Default', name: 'Ask before edits', description: 'Asks before it changes anything' },
    { id: 'AcceptEdits', name: 'Accept edits', description: 'Edits files without asking' },
    { id: 'Plan', name: 'Plan', description: 'Plans, and changes nothing' },
  ],
  accounts: [{ id: 'me', name: 'me@example.com' }, { id: 'work', name: 'work@example.com' }],
  harnesses: [
    { id: 'claude', name: 'Claude Code', accounts: [{ id: 'me', name: 'me@example.com' }, { id: 'work', name: 'work@example.com' }] },
    { id: 'codex', name: 'Codex', accounts: [] },
  ],
};
// The agent's `/` commands, as `commands` carries them.
const commands = {
  type: 'commands', session: 'c1',
  commands: [
    { name: 'goal', description: 'Keep working until an objective is met', hint: '[pause|resume|clear]' },
    { name: 'compact', description: 'Clear the conversation but keep a summary in context', hint: '<optional instructions>' },
    { name: 'clear', description: 'Start a new conversation', aliases: ['new', 'reset'] },
    { name: 'context', description: 'Show context usage' },
    { name: 'model', description: 'Choose the model', hint: '<optional model>' },
    { name: 'usage', description: 'Show plan usage', aliases: ['cost', 'stats'] },
    { name: 'code-review', description: 'Review the current diff for correctness bugs', aliases: ['review'] },
  ],
};
// The session's meters, as `meters` carries them.
const meters = {
  type: 'meters', session: 'c1',
  meters: [
    { name: 'Current session', value: '42% used', percent: 42, notes: ['About 10% in this chat, 32% elsewhere', 'Resets 4:00 PM'] },
    { name: 'Weekly', value: '12% used', percent: 12 },
    { name: 'Context window', value: '50k of 200k', percent: 25 },
    { name: 'Tokens spent', value: '6.3k', notes: ['1.3k new, not from the cache', '5k read from cache'] },
    { name: 'Prompt cache', value: '58m left', notes: ['83% read from cache'] },
    { name: 'Subagents', value: '0 running of 1' },
    { name: 'Resources', value: '12% CPU, 320.0 MB', notes: ['2 processes'] },
    { name: 'Git', value: 'main', notes: ['2 changed files'] },
  ],
};
// Every harness's accounts and their usage, as `accounts` carries them: the usual sign-in first.
const accounts = {
  type: 'accounts',
  harnesses: [
    {
      id: 'claude', name: 'Claude Code',
      accounts: [
        { id: '', name: 'me@example.com', detail: 'Max', usual: true, meters: [
          { name: 'Current session', value: '42% used', percent: 42, notes: ['Resets 16:00'] },
          { name: 'Weekly', value: '19% used', percent: 19, notes: ['Resets Mon 11:00'] },
        ] },
        { id: 'work', name: 'work@example.com', detail: 'Pro', limit: 'Usage limit reached, resets 18:30', meters: [
          { name: 'Current session', value: '100% used', percent: 100, notes: ['Resets 18:30'] },
        ] },
      ],
    },
    { id: 'codex', name: 'Codex', accounts: [{ id: '', name: 'Default Codex sign-in', usual: true }] },
  ],
};
const questions = {
  type: 'permission', session: 'c1', request: 'q1', title: 'Claude Code has questions', detail: '',
  questions: [
    { header: 'Library', text: 'Which test library should it use?', multi_select: false, options: [{ id: 'node:test', name: 'node:test' }, { id: 'vitest', name: 'vitest', description: 'Fast' }] },
    { header: 'Checks', text: 'Which checks should run?', multi_select: true, options: [{ id: 'types', name: 'Types' }, { id: 'lint', name: 'Lint' }, { id: 'unit', name: 'Unit tests' }] },
  ],
};
const permission = { type: 'permission', session: 'c1', request: 'r1', title: 'Allow Claude Code to run this command?', detail: 'cargo test -p vortex-settings --lib watch' };

/** Files the phone is sending, by upload id. @type {Record<string, { name: string, parts: Buffer[] }>} */
const uploads = {};

/** @param {object} message */
async function send(message) {
  socket.send(await channel.seal(new TextEncoder().encode(JSON.stringify(message))));
}

const socket = new WebSocket(`${origin.replace('http', 'ws')}/room/${room}?role=desktop`);
socket.binaryType = 'arraybuffer';
socket.addEventListener('message', async (event) => {
  if (event.data === 'phone-joined') {
    await send({ type: 'hello', protocol: 1, vortex: '1.4.0', receipts: true });
    await send({ type: 'theme', name: 'Vortex Dark', light, dark });
    await send({ type: 'themes', themes: [{ name: 'Vortex Dark', look: 'dark', palette: dark }, { name: 'Dracula', look: 'dark', palette: { ...dark, background: '#282a36' } }, { name: 'One Light', look: 'light', palette: { ...light, background: '#fafafa' } }] });
    await send({ type: 'sessions', sessions, harnesses: controls.harnesses });
    await send(accounts);
    return;
  }
  if (!(event.data instanceof ArrayBuffer)) return;
  const message = JSON.parse(new TextDecoder().decode(await channel.open(new Uint8Array(event.data))));
  console.log('phone:', JSON.stringify(message));
  if (message.type === 'set_account' && message.harness && message.harness !== controls.harness) {
    // As Vortex does: the chat continues in the other harness, which is then its own.
    if (!controls.harnesses.some((one) => one.id === message.harness)) {
      await send({ type: 'refused', text: 'Vortex does not offer that harness for this session.' });
      return;
    }
    console.log('continued in', message.harness);
    const other = controls.harnesses.find((one) => one.id !== message.harness);
    await send({ ...controls, session: message.session, harness: message.harness, account: message.account, accounts: [], harnesses: [{ ...other }, controls.harnesses.find((one) => one.id === message.harness)] });
    return;
  }
  if (['set_model', 'set_effort', 'set_mode', 'set_account'].includes(message.type)) {
    // As Vortex does: an unknown choice is refused, a known one is made and told back.
    const key = message.type.slice(4);
    const lists = { model: controls.models, effort: controls.models.find((m) => m.id === controls.model)?.efforts, mode: controls.modes, account: controls.accounts };
    if (!lists[key]?.some((one) => one.id === message[key])) {
      await send({ type: 'refused', text: `Vortex does not offer that ${key}.` });
      return;
    }
    if (key === 'account' && controls.running) {
      await send({ type: 'refused', text: 'Wait for the turn to end, or stop it, before changing the account.' });
      return;
    }
    Object.assign(controls, { [key]: message[key] });
    await send(controls);
    return;
  }
  if (message.type === 'stop') {
    controls.running = false;
    controls.working = '';
    delete controls.started_at;
    await send(controls);
    return;
  }
  if (message.type === 'new_session') {
    if (!controls.harnesses.some((one) => one.id === message.harness)) {
      await send({ type: 'refused', text: 'Vortex does not offer that harness.' });
      return;
    }
    sessions.push({ id: 'c9', title: 'New session', project: 'vortex', status: 'idle', harness: message.harness, model: 'Opus 5.5', account: message.account });
    entries.c9 = [];
    await send({ type: 'sessions', sessions, harnesses: controls.harnesses });
    return;
  }
  if (message.type === 'answer_questions') {
    console.log('answers:', JSON.stringify(message.answers));
    return;
  }
  if (message.type === 'attach') {
    const held = (uploads[message.upload] ??= { name: message.name, parts: [] });
    held.parts[message.part] = Buffer.from(message.data, 'base64');
    return;
  }
  if (message.type === 'send') {
    // As Vortex shows a message sent with files: here, their names and sizes as they arrived.
    const files = (message.attachments ?? []).map((/** @type {string} */ id) => `${uploads[id]?.name} (${Buffer.concat(uploads[id]?.parts ?? []).length} B)`);
    const row = { id: 1000 + Object.keys(uploads).length, kind: 'user', text: [message.text, files.length ? `Files: ${files.join(', ')}` : ''].filter(Boolean).join('\n') };
    (entries[message.session] ??= []).push(row);
    if (message.receipt) await send({ type: 'received', receipt: message.receipt, taken: true });
    await send({ type: 'entries', session: message.session, replace: false, entries: [row] });
    return;
  }
  if (message.type === 'subagent') {
    await send({ type: 'page', session: message.session, key: `subagent:${message.entry}`, title: 'Find where the watcher starts', text: 'Done\n\nAsked:\nFind the watcher\n\n1. Read watch.rs\nResult:\nuse std::time;\n\n2. Said:\nIt starts in main.\n\nReport:\nIt starts in main.' });
    return;
  }
  if (message.type === 'processes') {
    await send({ type: 'processes', session: message.session, more: 0, processes: [
      { pid: 100, depth: 0, name: 'claude', command: 'claude --resume', cpu: '12%', memory: '300.0 MB', up: '5m', cwd: '/Users/me/work/vortex' },
      { pid: 101, depth: 1, name: 'cargo', command: 'cargo test --workspace --all-features -- --nocapture', cpu: '1%', memory: '20.0 MB', up: '1m' },
    ] });
    return;
  }
  if (message.type === 'history') {
    await send({ type: 'history', session: message.session, commits: [
      { id: 'a1b2c3d4e5f6', subject: 'Fix the flaky watcher test', author: 'Ada', date: 'Dec 7, 2026, 10:15', refs: ['main'] },
      { id: 'b2c3d4e5f6a1', subject: 'Add the history page', author: 'Ada', date: 'Dec 6, 2026, 18:02' },
    ] });
    return;
  }
  if (message.type === 'commit') {
    await send({ type: 'page', session: message.session, key: `commit:${message.id}`, title: 'a1b2c3d', text: '1 files, +2 −1\n\ndiff --git a/watch.rs b/watch.rs\n@@ -1 +1 @@\n-let patched = false;\n+let patched = true;' });
    return;
  }
  if (message.type === 'picture') {
    const data = pictureData[`${message.session}/${message.entry}/${message.index}`];
    if (!data) {
      await send({ type: 'picture_missing', session: message.session, entry: message.entry, index: message.index });
      return;
    }
    const parts = Math.ceil(data.length / PIECE);
    for (let part = 0; part < parts; part++) {
      await send({ type: 'picture', session: message.session, entry: message.entry, index: message.index, media_type: 'image/png', part, parts, data: data.subarray(part * PIECE, (part + 1) * PIECE).toString('base64') });
    }
    return;
  }
  if (message.type === 'watch') {
    // In two parts, as Vortex sends a long transcript: the phone must not show the first alone.
    const all = entries[message.session] ?? [];
    const half = Math.ceil(all.length / 2);
    if (all.length > 10) {
      await send({ type: 'entries', session: message.session, replace: true, more: true, entries: all.slice(0, half) });
      await new Promise((done) => setTimeout(done, 120));
      await send({ type: 'entries', session: message.session, replace: false, entries: all.slice(half) });
    } else {
      await send({ type: 'entries', session: message.session, replace: true, entries: all });
    }
    if (message.session === 'c2') {
      // A message that grows, as one being written does.
      const words = Array.from({ length: 40 }, (_, i) => (i % 8 === 7 ? `part ${i}.\n\n` : `word${i}`));
      words.forEach((_, i) => setTimeout(() => send({ type: 'entries', session: 'c2', replace: false, entries: [{ id: 2, kind: 'agent', text: words.slice(0, i + 1).join(' ') }] }), 1500 + i * 330));
      // A row far above the end grows while the reader is further down, as a tool that finishes does.
      setTimeout(() => send({ type: 'entries', session: 'c2', replace: false, entries: [{ id: 11, kind: 'notice', text: `Step 2 grown: ${'a longer account of what was done '.repeat(30)}` }] }), 7000);
    }
    if (message.session === 'c3') {
      // A chat on the harness's own sign-in: no account named.
      await send({ ...controls, session: 'c3', account: '', limit: 'Usage limit reached, resets 18:30' });
    }
    if (message.session === 'c1') {
      await send(controls);
      await send(meters);
      await send(commands);
      await send(permission);
      // Later, a turn runs (Stop shows) and the agent asks questions.
      // The turn began a minute and five seconds before it says so: the phone counts on from there.
      setTimeout(() => { controls.running = true; controls.working = 'Crafting'; controls.started_at = Date.now() - 65000; send(controls); }, 3000);
      // The thought under way counts its tokens on.
      setTimeout(() => send({ type: 'entries', session: 'c1', replace: false, entries: [{ id: 13, kind: 'thought', text: 'Thinking \u00b7 ~380 tokens' }] }), 4000);
      setTimeout(() => send(questions), 6000);
      // The meters change with each request, apart from the settings.
      setTimeout(() => send({ ...meters, meters: meters.meters.map((one) => (one.name === 'Weekly' ? { ...one, percent: 13 } : one)) }), 5000);
      // The running tool finishes a little later, to see a row change in place.
      setTimeout(() => send({ type: 'entries', session: 'c1', replace: false, entries: [{ id: 6, kind: 'tool', status: 'ok', text: 'Edit', detail: 'crates/vortex-settings/src/watch.rs\n\nResult:\nThe file was updated.' }] }), 4000);
    }
  }
});
socket.addEventListener('close', (event) => console.log('relay closed', event.code, event.reason));
socket.addEventListener('error', () => console.log('relay error'));
