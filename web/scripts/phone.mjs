// A phone for the end-to-end test in vortex-remote: connects to the relay in
// the link it is given, sends `watch`, and prints the first message Vortex
// sends back. Run by `cargo test -p vortex-remote -- --ignored`.
import { Channel, fromBase64Url } from '../public/channel.js';
import { parseFragment } from '../public/state.js';

const [link, origin] = process.argv.slice(2);
const pairing = parseFragment(new URL(link).hash);
if (!pairing) throw new Error('not a pairing link');
const channel = await Channel.create(fromBase64Url(pairing.key), 'phone');
const socket = new WebSocket(`${origin.replace('http', 'ws')}/room/${pairing.room}?role=phone`);
socket.binaryType = 'arraybuffer';
socket.addEventListener('open', async () => {
  const watch = new TextEncoder().encode(JSON.stringify({ type: 'watch', session: 's1' }));
  socket.send(await channel.seal(watch));
});
socket.addEventListener('message', async (event) => {
  const plain = await channel.open(new Uint8Array(event.data));
  console.log(new TextDecoder().decode(plain));
  socket.close();
  process.exit(0);
});
setTimeout(() => process.exit(1), 15000);
