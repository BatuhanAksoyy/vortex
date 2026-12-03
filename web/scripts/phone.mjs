// A phone for the end-to-end test in vortex-remote: uses the invitation in the
// link it is given, to be let in; then connects to the pairing it is handed,
// sends `watch`, and prints the first message Vortex sends back. Run by
// `cargo test -p vortex-remote -- --ignored`.
import { Channel, fromBase64Url } from '../public/channel.js';
import { newNonce, openGrant, claimText, pairCode } from '../public/invite.js';
import { parseInvite } from '../public/state.js';

const [link, origin] = process.argv.slice(2);
const invite = parseInvite(new URL(link).hash);
if (!invite) throw new Error('not an invitation');
const websocket = (/** @type {string} */ room) => {
  const socket = new WebSocket(`${origin.replace('http', 'ws')}/room/${room}?role=phone`);
  socket.binaryType = 'arraybuffer';
  return socket;
};

const secret = fromBase64Url(invite.key);
const nonce = newNonce();
const invited = await Channel.create(secret, 'phone', undefined, true);
const asking = websocket(invite.room);
asking.addEventListener('open', async () => {
  console.error(`code ${await pairCode(secret, nonce)}`);
  asking.send(await invited.seal(new TextEncoder().encode(claimText('Test phone', nonce))));
});
asking.addEventListener('message', async (event) => {
  const message = JSON.parse(new TextDecoder().decode(await invited.open(new Uint8Array(event.data))));
  if (message.type !== 'pair_grant') return;
  const pairing = await openGrant(secret, nonce, message.sealed);
  asking.close();
  const channel = await Channel.create(fromBase64Url(pairing.key), 'phone');
  const socket = websocket(pairing.room);
  socket.addEventListener('open', async () => {
    const watch = new TextEncoder().encode(JSON.stringify({ type: 'watch', session: 's1' }));
    socket.send(await channel.seal(watch));
  });
  socket.addEventListener('message', async (reply) => {
    console.log(new TextDecoder().decode(await channel.open(new Uint8Array(reply.data))));
    socket.close();
    process.exit(0);
  });
});
setTimeout(() => process.exit(1), 15000);
