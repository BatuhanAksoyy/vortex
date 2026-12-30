import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  CLOSE_RATE,
  CLOSE_REPLACED,
  CLOSE_TOO_BIG,
  MAX_FRAME,
  MAX_PER_SECOND,
  PHONE_JOINED,
  DESKTOP_GONE,
  PHONE_LEFT,
  LOOKING_FOR,
  PUSH_GAP,
  isLooking,
  forward,
  isRole,
  readNote,
  shouldPush,
  join,
  leave,
  other,
} from '../src/relay.js';

/** A socket that remembers what it was given. */
function peer() {
  /** @type {(string | ArrayBuffer)[]} */
  const sent = [];
  /** @type {number[]} */
  const closed = [];
  return { sent, closed, send: (/** @type {string | ArrayBuffer} */ d) => sent.push(d), close: (/** @type {number} */ c) => closed.push(c) };
}

test('roles are the desktop and the phone, each the other of the other', () => {
  assert.ok(isRole('desktop') && isRole('phone'));
  assert.ok(!isRole('admin') && !isRole(''));
  assert.equal(other('desktop'), 'phone');
  assert.equal(other('phone'), 'desktop');
});

test('a newer socket replaces the older of its role', () => {
  const old = peer();
  join('desktop', peer(), [old], () => []);
  assert.deepEqual(old.closed, [CLOSE_REPLACED]);
});

test('the desktop is told when the phone joins, and not the other way', () => {
  const desktop = peer();
  const phone = peer();
  join('phone', phone, [], (role) => (role === 'desktop' ? [desktop] : []));
  assert.deepEqual(desktop.sent, [PHONE_JOINED]);
  assert.deepEqual(phone.sent, []);
});

test('a desktop that comes second is told the phone is already there', () => {
  const desktop = peer();
  const phone = peer();
  join('desktop', desktop, [], (role) => (role === 'phone' ? [phone] : []));
  assert.deepEqual(desktop.sent, [PHONE_JOINED]);
  assert.deepEqual(phone.sent, []);
  const alone = peer();
  join('desktop', alone, [], () => []);
  assert.deepEqual(alone.sent, []);
});

test('a frame goes to the other role only, as it came', () => {
  const desktop = peer();
  const phone = peer();
  const inRole = (/** @type {string} */ role) => (role === 'desktop' ? [desktop] : [phone]);
  const frame = new Uint8Array([1, 2, 3]).buffer;
  forward('desktop', /** @type {any} */ (desktop), frame, inRole, new Map(), 0);
  assert.deepEqual(phone.sent, [frame]);
  assert.deepEqual(desktop.sent, []);
});

test('text from a client never passes: only the relay speaks in text', () => {
  const desktop = peer();
  const phone = peer();
  const inRole = (/** @type {string} */ role) => (role === 'desktop' ? [desktop] : [phone]);
  forward('phone', /** @type {any} */ (phone), PHONE_JOINED, inRole, new Map(), 0);
  assert.deepEqual(desktop.sent, []);
});

test('a frame too big closes its sender', () => {
  const desktop = peer();
  forward('desktop', /** @type {any} */ (desktop), new ArrayBuffer(MAX_FRAME + 1), () => [], new Map(), 0);
  assert.deepEqual(desktop.closed, [CLOSE_TOO_BIG]);
});

test('a socket that sends too fast is closed, and the next second is a fresh count', () => {
  const phone = peer();
  const desktop = peer();
  const rates = new Map();
  const frame = new ArrayBuffer(1);
  for (let i = 0; i < MAX_PER_SECOND; i++) {
    forward('phone', /** @type {any} */ (phone), frame, () => [desktop], rates, 5000);
  }
  assert.deepEqual(phone.closed, []);
  forward('phone', /** @type {any} */ (phone), frame, () => [desktop], rates, 5999);
  assert.deepEqual(phone.closed, [CLOSE_RATE]);
  assert.equal(desktop.sent.length, MAX_PER_SECOND);
  const later = peer();
  forward('phone', /** @type {any} */ (later), frame, () => [desktop], rates, 6000);
  assert.deepEqual(later.closed, []);
});

test('each side is told when the last of the other goes, and not when one is replaced', () => {
  const desktop = peer();
  const old = peer();
  const fresh = peer();
  let phones = [old, fresh];
  const inRole = (/** @type {string} */ role) => (role === 'desktop' ? [desktop] : phones);
  leave('phone', /** @type {any} */ (old), inRole);
  assert.deepEqual(desktop.sent, [], 'another phone is still there');
  phones = [fresh];
  leave('phone', /** @type {any} */ (fresh), inRole);
  assert.deepEqual(desktop.sent, [PHONE_LEFT]);
  leave('desktop', /** @type {any} */ (peer()), inRole);
  assert.deepEqual(fresh.sent, [], 'another desktop took its place');
  leave('desktop', /** @type {any} */ (desktop), inRole);
  assert.deepEqual(fresh.sent, [DESKTOP_GONE]);
  assert.deepEqual(desktop.sent, [PHONE_LEFT]);
});

test('a phone that finds no desktop is told so', () => {
  const phone = peer();
  join('phone', /** @type {any} */ (phone), [], () => []);
  assert.deepEqual(phone.sent, [DESKTOP_GONE]);
  const met = peer();
  join('phone', /** @type {any} */ (met), [], (role) => (role === 'desktop' ? [/** @type {any} */ (peer())] : []));
  assert.deepEqual(met.sent, []);
});

test('a desktop may say what to wake the phone for, a phone whether it is looking, and nothing else is understood', () => {
  assert.deepEqual(readNote('desktop', 'notify:ask'), { note: 'notify', kind: 'ask' });
  assert.deepEqual(readNote('desktop', 'notify:done'), { note: 'notify', kind: 'done' });
  assert.equal(readNote('desktop', 'notify:everything'), null);
  assert.equal(readNote('desktop', 'visible'), null, 'a desktop does not speak for a phone');
  assert.deepEqual(readNote('phone', 'visible'), { note: 'visible', visible: true });
  assert.deepEqual(readNote('phone', 'hidden'), { note: 'visible', visible: false });
  assert.deepEqual(readNote('phone', 'ping'), { note: 'ping' }, 'the phone checks that the relay can still hear it');
  assert.equal(readNote('desktop', 'ping'), null, 'a desktop cannot use the phone heartbeat');
  assert.equal(readNote('phone', 'notify:ask'), null, 'a phone cannot wake itself');
  assert.equal(readNote('phone', PHONE_JOINED), null, 'nor say what the relay says');
});

test('a push goes only to a phone that asked for it and is not looking, and not twice in a moment', () => {
  const sub = { kinds: ['ask'] };
  assert.equal(shouldPush(sub, 'ask', [], undefined, 0), true, 'no phone open at all');
  assert.equal(shouldPush(sub, 'ask', [false], undefined, 0), true, 'open but in the background');
  assert.equal(shouldPush(sub, 'ask', [false, true], undefined, 0), false, 'one is looking');
  assert.equal(shouldPush(sub, 'done', [], undefined, 0), false, 'not a kind it asked for');
  assert.equal(shouldPush(undefined, 'ask', [], undefined, 0), false, 'no subscription');
  assert.equal(shouldPush(sub, 'ask', [], 1000, 1000 + PUSH_GAP - 1), false);
  assert.equal(shouldPush(sub, 'ask', [], 1000, 1000 + PUSH_GAP), true);
});

/** A socket that was closed and is listed still: it throws when given anything. */
function closedPeer() {
  return {
    send: () => {
      throw new TypeError("Can't call WebSocket send() after close()");
    },
    close: () => {
      throw new TypeError('already closed');
    },
  };
}

test('a socket that was replaced and is listed still does not keep the frame from the one that took its place', () => {
  const desktop = peer();
  const stale = closedPeer();
  const phone = peer();
  const frame = new Uint8Array([1, 2, 3]).buffer;
  forward('desktop', /** @type {any} */ (desktop), frame, (role) => (role === 'phone' ? [stale, phone] : [desktop]), new Map(), 0);
  assert.deepEqual(phone.sent, [frame], 'the phone that is there is given the frame');
  // Joining as the newer socket closes the stale one, which may throw, and still tells the desktop.
  const told = peer();
  join('phone', phone, [stale], () => [told]);
  assert.deepEqual(told.sent, [PHONE_JOINED]);
  leave('phone', stale, (role) => (role === 'phone' ? [stale] : [told]));
  assert.deepEqual(told.sent, [PHONE_JOINED, PHONE_LEFT]);
});

test('a phone is looking only while it is heard from', () => {
  assert.equal(isLooking({ visible: true, heard: 1000 }, 1000 + LOOKING_FOR - 1), true);
  assert.equal(isLooking({ visible: true, heard: 1000 }, 1000 + LOOKING_FOR), false, 'frozen before it could say it hid');
  assert.equal(isLooking({ visible: false, heard: 1000 }, 1000), false, 'it said it hid');
  assert.equal(isLooking({ visible: true }, 1_000_000), false, 'never heard');
});
