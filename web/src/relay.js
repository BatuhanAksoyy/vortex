// What a room does with the sockets in it, apart from Cloudflare's API so it
// can be tested without it. A room holds at most one desktop and one phone and
// passes each one's binary frames to the other. It cannot read them.

export const ROLES = ['desktop', 'phone'];
/** Larger frames are refused; a transcript is sent in pieces. */
export const MAX_FRAME = 256 * 1024;
/** Frames a socket may send in a second. */
export const MAX_PER_SECOND = 100;
/** Sent to the desktop when the phone joins, so it sends the state again. */
export const PHONE_JOINED = 'phone-joined';
/** Sent to the desktop when the last phone goes, so it stops sending what nobody reads. */
export const PHONE_LEFT = 'phone-left';
/** Sent to the phone when no desktop is there, as it goes or as the phone joins: nothing it sends would be read. */
export const DESKTOP_GONE = 'desktop-gone';

export const CLOSE_REPLACED = 4000;
export const CLOSE_TOO_BIG = 1009;
export const CLOSE_RATE = 4008;

/**
 * @typedef {{ send(data: string | ArrayBuffer): void, close(code: number, reason: string): void }} Peer
 * @typedef {'desktop' | 'phone'} Role
 */

/** @param {string} role @returns {role is Role} */
export function isRole(role) {
  return ROLES.includes(role);
}

/** @param {Role} role @returns {Role} */
export function other(role) {
  return role === 'desktop' ? 'phone' : 'desktop';
}

/**
 * Gives `data` to each of `peers`. A socket that was closed, as one that a
 * newer one replaced is, may still be listed until its close finishes, and
 * sending to it throws: that must not keep the frame from the sockets after
 * it, which is where the one that took its place is.
 * @param {Peer[]} peers
 * @param {string | ArrayBuffer} data
 */
function deliver(peers, data) {
  for (const peer of peers) {
    try {
      peer.send(data);
    } catch {
      // Gone; its close is handled when it comes.
    }
  }
}

/** @param {Peer} peer @param {number} code @param {string} reason */
function closeQuietly(peer, code, reason) {
  try {
    peer.close(code, reason);
  } catch {
    // Already closed.
  }
}

/**
 * A socket joins as `role`, and takes the place of the one already there.
 * Whichever of the two came second makes the desktop send the state: the
 * desktop is told of a phone that is there, as the phone arrives or as the
 * desktop does. A phone that finds no desktop is told so.
 * @param {Role} role
 * @param {Peer} joined
 * @param {Peer[]} before  the sockets of `role` that were there
 * @param {(role: Role) => Peer[]} inRole
 */
export function join(role, joined, before, inRole) {
  for (const old of before) closeQuietly(old, CLOSE_REPLACED, 'replaced by a newer connection');
  if (role === 'phone') {
    const desktops = inRole('desktop');
    deliver(desktops, PHONE_JOINED);
    if (desktops.length === 0) deliver([joined], DESKTOP_GONE);
  } else if (inRole('phone').length > 0) {
    deliver([joined], PHONE_JOINED);
  }
}

/**
 * A socket has gone. When it was the last of its role, the other side is
 * told: a desktop stops sending, as each frame costs the relay a billed
 * request, and a phone says that nobody reads what it sends.
 * @param {Role} role
 * @param {Peer} closing
 * @param {(role: Role) => Peer[]} inRole
 */
export function leave(role, closing, inRole) {
  if (inRole(role).some((peer) => peer !== closing)) return;
  deliver(inRole(other(role)), role === 'phone' ? PHONE_LEFT : DESKTOP_GONE);
}

/** What a desktop may say in text, and what a phone may say of itself or its connection. */
export const KINDS = ['ask', 'done'];
/** A push of one kind is sent at most this often, in milliseconds. */
export const PUSH_GAP = 5000;

/**
 * Reads a text frame. Only a short list of words is understood and nothing
 * of it is passed on: the relay never forwards text.
 * @param {Role} role
 * @param {string} text
 * @returns {{ note: 'notify', kind: string } | { note: 'visible', visible: boolean } | { note: 'ping' } | null}
 */
export function readNote(role, text) {
  if (role === 'desktop') {
    const kind = text.startsWith('notify:') ? text.slice('notify:'.length) : '';
    return KINDS.includes(kind) ? { note: 'notify', kind } : null;
  }
  if (text === 'visible' || text === 'hidden') return { note: 'visible', visible: text === 'visible' };
  if (text === 'ping') return { note: 'ping' };
  return null;
}

/** How long a phone's word that it shows the app holds without it being heard again: it pings every 15 seconds, and a page the system froze does not. */
export const LOOKING_FOR = 45000;

/**
 * Whether a phone socket is showing the app: it said so, or has not said
 * otherwise, and was heard from lately. A page that went to the background
 * and was frozen before its word got out would otherwise be looking for good.
 * @param {{ visible?: boolean, heard?: number } | null | undefined} attachment
 * @param {number} now
 */
export function isLooking(attachment, now) {
  return attachment?.visible !== false && now - (attachment?.heard ?? 0) < LOOKING_FOR;
}

/**
 * Whether to wake the phone for `kind`: it has asked for that kind, no open
 * phone is showing the app, and one was not sent just now. A phone that is
 * looking at the app needs no push, and an iPhone would count one it did not
 * show against the subscription.
 * @param {{ kinds: string[] } | undefined} subscription
 * @param {string} kind
 * @param {boolean[]} visible  for each phone socket that is open, whether its app is showing
 * @param {number | undefined} last  when a push of this kind was last sent
 * @param {number} now
 */
export function shouldPush(subscription, kind, visible, last, now) {
  if (!subscription?.kinds.includes(kind)) return false;
  if (visible.some(Boolean)) return false;
  return last === undefined || now - last >= PUSH_GAP;
}

/**
 * Counts a frame against the socket's rate; false when it sends too fast.
 * @param {Peer} from
 * @param {Map<Peer, { second: number, count: number }>} rates
 * @param {number} now  milliseconds
 */
export function withinRate(from, rates, now) {
  const second = Math.floor(now / 1000);
  const rate = rates.get(from);
  if (!rate || rate.second !== second) {
    rates.set(from, { second, count: 1 });
    return true;
  }
  return ++rate.count <= MAX_PER_SECOND;
}

/**
 * Passes a frame on. Only binary frames pass; the relay's own notes are text.
 * @param {Role} role  who sent it
 * @param {Peer} from
 * @param {string | ArrayBuffer} data
 * @param {(role: Role) => Peer[]} inRole
 * @param {Map<Peer, { second: number, count: number }>} rates
 * @param {number} now  milliseconds
 */
export function forward(role, from, data, inRole, rates, now) {
  if (typeof data === 'string') return;
  if (data.byteLength > MAX_FRAME) {
    closeQuietly(from, CLOSE_TOO_BIG, 'frame too big');
    return;
  }
  if (!withinRate(from, rates, now)) {
    closeQuietly(from, CLOSE_RATE, 'too many frames');
    return;
  }
  deliver(inRole(other(role)), data);
}
