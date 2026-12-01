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
 * A socket joins as `role`, and takes the place of the one already there.
 * Whichever of the two came second makes the desktop send the state: the
 * desktop is told of a phone that is there, as the phone arrives or as the
 * desktop does.
 * @param {Role} role
 * @param {Peer} joined
 * @param {Peer[]} before  the sockets of `role` that were there
 * @param {(role: Role) => Peer[]} inRole
 */
export function join(role, joined, before, inRole) {
  for (const old of before) old.close(CLOSE_REPLACED, 'replaced by a newer connection');
  if (role === 'phone') {
    for (const desktop of inRole('desktop')) desktop.send(PHONE_JOINED);
  } else if (inRole('phone').length > 0) {
    joined.send(PHONE_JOINED);
  }
}

/**
 * A socket has gone. When it was the last phone, the desktops are told, so
 * they stop sending: each frame costs the relay a billed request.
 * @param {Role} role
 * @param {Peer} closing
 * @param {(role: Role) => Peer[]} inRole
 */
export function leave(role, closing, inRole) {
  if (role !== 'phone') return;
  if (inRole('phone').some((phone) => phone !== closing)) return;
  for (const desktop of inRole('desktop')) desktop.send(PHONE_LEFT);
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
    from.close(CLOSE_TOO_BIG, 'frame too big');
    return;
  }
  const second = Math.floor(now / 1000);
  const rate = rates.get(from);
  if (!rate || rate.second !== second) {
    rates.set(from, { second, count: 1 });
  } else if (++rate.count > MAX_PER_SECOND) {
    from.close(CLOSE_RATE, 'too many frames');
    return;
  }
  for (const peer of inRole(other(role))) peer.send(data);
}
