// Notifications: the relay wakes this app, through the browser's push
// service, when an agent waits for the person or a turn ends. What it sends
// is the kind of event only, encrypted for this phone (web/src/push.js).

import { fromBase64Url } from './channel.js';

/** @typedef {{ ask: boolean, done: boolean }} Kinds */

export const supported = () => 'serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window;
export const installed = () =>
  window.matchMedia('(display-mode: standalone)').matches || /** @type {any} */ (navigator).standalone === true;
export const isIos = () => /iPad|iPhone|iPod/.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);

/** @param {string} room */
const route = (room) => `/room/${room}/push`;

/** @param {Kinds} kinds */
const wanted = (kinds) => Object.entries(kinds).filter(([, on]) => on).map(([kind]) => kind);

async function registration() {
  return navigator.serviceWorker.ready;
}

/** The subscription this phone has, if any: without the person's leave there is none to ask for. */
export async function current() {
  if (!supported() || Notification.permission !== 'granted') return null;
  return (await registration()).pushManager.getSubscription();
}

/**
 * Subscribes to what this relay signs, and tells the relay where to send.
 * A relay that lost its key (its storage was wiped) has another now, and the
 * old subscription is no use: it is replaced.
 * @param {string} room
 * @param {Kinds} kinds
 */
export async function subscribe(room, kinds) {
  const reply = await fetch(route(room));
  if (!reply.ok) throw new Error('The relay did not give its key.');
  const key = fromBase64Url(/** @type {{ key: string }} */ (await reply.json()).key);
  const { pushManager } = await registration();
  let subscription = await pushManager.getSubscription();
  const held = subscription?.options.applicationServerKey;
  if (subscription && (!held || !sameBytes(new Uint8Array(held), key))) {
    await subscription.unsubscribe();
    subscription = null;
  }
  subscription ??= await pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key });
  const { endpoint, keys } = subscription.toJSON();
  const response = await fetch(route(room), {
    method: 'PUT',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ endpoint, keys, kinds: wanted(kinds) }),
  });
  if (!response.ok) throw new Error('The relay did not take the subscription: this browser’s push service is not one it knows.');
}

/**
 * What the push service answered to the relay's last push, since a refusal is
 * seen nowhere else.
 * @param {string} room
 * @returns {Promise<{ kind: string, status: number, at: number } | null>}
 */
export async function lastPush(room) {
  const reply = await fetch(route(room));
  return reply.ok ? /** @type {{ sent: { kind: string, status: number, at: number } | null }} */ (await reply.json()).sent : null;
}

/**
 * Takes the room's record of this phone off the relay, and keeps the
 * browser's subscription, for the room that replaces it.
 * @param {string} room
 */
export async function forget(room) {
  await fetch(route(room), { method: 'DELETE' }).catch(() => undefined);
}

/** @param {string} room */
export async function unsubscribe(room) {
  await fetch(route(room), { method: 'DELETE' }).catch(() => undefined);
  await (await current())?.unsubscribe();
}

/**
 * @param {Uint8Array} a
 * @param {Uint8Array} b
 */
function sameBytes(a, b) {
  return a.length === b.length && a.every((byte, at) => byte === b[at]);
}
