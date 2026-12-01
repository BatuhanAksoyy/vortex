// A stand-in for Vortex, for trying the phone app against a relay from
// `npm run dev`: it makes a pairing, prints the link, and sends sample
// sessions, a theme and a permission request to the phone that opens it.
//
//   node scripts/desktop.mjs [http://localhost:8787]
import { webcrypto } from 'node:crypto';
import { Channel } from '../public/channel.js';

const origin = process.argv[2] ?? 'http://localhost:8787';
const url64 = (/** @type {Uint8Array} */ bytes) => Buffer.from(bytes).toString('base64url');
const room = url64(webcrypto.getRandomValues(new Uint8Array(16)));
const secret = webcrypto.getRandomValues(new Uint8Array(32));
const channel = await Channel.create(secret, 'desktop');
console.log(`${origin}/#v=1&room=${room}&key=${url64(secret)}`);

const dark = { background: '#1f1f1f', surface: '#181818', text: '#cccccc', muted: '#9d9d9d', border: '#3c3c3c', accent: '#2f81f7', on_accent: '#ffffff', danger: '#f97066', success: '#4cc38a' };
const light = { background: '#ffffff', surface: '#f3f3f3', text: '#3b3b3b', muted: '#6e6e6e', border: '#e5e5e5', accent: '#b85c3e', on_accent: '#ffffff', danger: '#c4261d', success: '#1e7e46' };
const sessions = [
  { id: 'c1', title: 'Fix the flaky watcher test', project: 'vortex', status: 'asking', harness: 'Claude Code', model: 'Opus 5.5', account: 'me@example.com' },
  { id: 'c2', title: 'Redesign the remote app', project: 'vortex', status: 'running', harness: 'Codex', model: 'GPT-5', account: '' },
  { id: 'c3', title: 'Write the changelog', project: 'notes', status: 'idle', harness: 'Claude Code', model: 'Sonnet 5.5', account: 'me@example.com' },
];
const entries = [
  { id: 1, kind: 'user', text: 'The watch test fails on CI. Can you look?', detail: '' },
  { id: 2, kind: 'agent', text: "I'll start by reading the test.\n\n```rust\nassert!(receiver.recv_timeout(Duration::from_secs(5)).is_ok());\n```\n\nIt waits five seconds for an event that never comes on this machine.", detail: '' },
  { id: 3, kind: 'tool', text: 'Read', detail: 'crates/vortex-settings/src/watch.rs\n\nResult:\nuse std::time::Duration;\n…' },
  { id: 4, kind: 'tool', text: 'Bash', detail: 'cargo test -p vortex-settings\n\nResult:\ntest watch::tests::reports_changes ... FAILED' },
  { id: 5, kind: 'notice', text: 'Interrupted', detail: '' },
];
const permission = { type: 'permission', session: 'c1', request: 'r1', title: 'Allow Claude Code to run this command?', detail: 'cargo test -p vortex-settings --lib watch' };

/** @param {object} message */
async function send(message) {
  socket.send(await channel.seal(new TextEncoder().encode(JSON.stringify(message))));
}

const socket = new WebSocket(`${origin.replace('http', 'ws')}/room/${room}?role=desktop`);
socket.binaryType = 'arraybuffer';
socket.addEventListener('message', async (event) => {
  if (event.data === 'phone-joined') {
    await send({ type: 'hello', protocol: 1, vortex: '1.4.0' });
    await send({ type: 'theme', name: 'Sample Blue', light, dark });
    await send({ type: 'sessions', sessions });
    return;
  }
  if (!(event.data instanceof ArrayBuffer)) return;
  const message = JSON.parse(new TextDecoder().decode(await channel.open(new Uint8Array(event.data))));
  console.log('phone:', JSON.stringify(message));
  if (message.type === 'watch') {
    await send({ type: 'entries', session: message.session, replace: true, entries });
    if (message.session === 'c1') await send(permission);
  }
});
socket.addEventListener('close', (event) => console.log('relay closed', event.code, event.reason));
socket.addEventListener('error', () => console.log('relay error'));
