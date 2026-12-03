import { DurableObject } from 'cloudflare:workers';
import { CLOSE_RATE, forward, isLooking, isRole, join, leave, readNote, shouldPush, withinRate } from './relay.js';
import { newVapid, readSubscription, send } from './push.js';

/** A room's name: 16 random bytes, base64url without padding. */
const ROOM = /^[A-Za-z0-9_-]{22}$/;

/** @typedef {{ ROOM: DurableObjectNamespace, ASSETS: Fetcher }} Env */

export default {
  /** @param {Request} request @param {Env} env */
  async fetch(request, env) {
    const url = new URL(request.url);
    const match = /^\/room\/([^/]+)(\/push)?$/.exec(url.pathname);
    if (!match) return withSecurityHeaders(await env.ASSETS.fetch(request), url);
    const room = env.ROOM.get(env.ROOM.idFromName(match[1] ?? ''));
    if (!ROOM.test(match[1] ?? '')) return new Response('Not found', { status: 404 });
    // What a phone says about its push subscription: HTTP, to the room it belongs to.
    if (match[2]) return room.fetch(request);
    const role = url.searchParams.get('role') ?? '';
    if (!isRole(role)) return new Response('Not found', { status: 404 });
    if (request.headers.get('Upgrade') !== 'websocket') {
      return new Response('Expected a WebSocket', { status: 426 });
    }
    return room.fetch(request);
  },
};

/**
 * Where the page may open sockets: its own host over wss, and over ws only on
 * this machine, where a relay is tried out.
 * @param {URL} url
 */
function connectSource(url) {
  const local = url.hostname === 'localhost' || url.hostname === '127.0.0.1';
  return local ? `ws://${url.host} wss://${url.host}` : `wss://${url.host}`;
}

/**
 * Which asset responses may do what: the page loads nothing from elsewhere.
 * @param {Response} response
 * @param {URL} url
 */
function withSecurityHeaders(response, url) {
  const headers = new Headers(response.headers);
  headers.set(
    'Content-Security-Policy',
    `default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob:; ` +
      `manifest-src 'self'; connect-src 'self' ${connectSource(url)}; ` +
      `base-uri 'none'; form-action 'none'; frame-ancestors 'none'`,
  );
  headers.set('X-Content-Type-Options', 'nosniff');
  headers.set('Referrer-Policy', 'no-referrer');
  return new Response(response.body, { status: response.status, headers });
}

/** One room: the desktop and the phone that share a pairing. */
export class Room extends DurableObject {
  /** @type {Map<WebSocket, { second: number, count: number }>} */
  rates = new Map();

  /** @param {Request} request */
  async fetch(request) {
    const url = new URL(request.url);
    if (url.pathname.endsWith('/push')) return this.subscription(request, url);
    const role = /** @type {'desktop' | 'phone'} */ (url.searchParams.get('role'));
    const [client, server] = Object.values(new WebSocketPair());
    const before = this.ctx.getWebSockets(role);
    this.ctx.acceptWebSocket(server, [role]);
    // Until a phone says its app is hidden it is taken to be showing, which sends no push.
    server.serializeAttachment({ visible: true, heard: Date.now() });
    join(role, server, before, (r) => this.ctx.getWebSockets(r));
    return new Response(null, { status: 101, webSocket: client });
  }

  /** The key the relay signs pushes with: made on first use and kept, so a relay needs nothing set up. */
  async vapid() {
    /** @type {{ privateKey: JsonWebKey, publicKey: string } | undefined} */
    let vapid = await this.ctx.storage.get('vapid');
    if (!vapid) {
      vapid = await newVapid();
      await this.ctx.storage.put('vapid', vapid);
    }
    return vapid;
  }

  /**
   * What the phone says of its push subscription: `GET` for the key to
   * subscribe to, `PUT` to give the subscription and what it wants to be
   * woken for, `DELETE` to take it back. The address in it is posted to, so
   * only a push service's is taken.
   * @param {Request} request
   * @param {URL} url
   */
  async subscription(request, url) {
    if (request.method === 'GET') return Response.json({ key: (await this.vapid()).publicKey, sent: (await this.ctx.storage.get('sent')) ?? null });
    if (request.method === 'DELETE') {
      await this.ctx.storage.delete('subscription');
      return new Response(null, { status: 204 });
    }
    if (request.method !== 'PUT') return new Response('Method not allowed', { status: 405 });
    const text = await request.text();
    if (text.length > 4096) return new Response('Too big', { status: 413 });
    const given = readSubscription(text);
    if (!given) return new Response('Not a subscription of a push service', { status: 400 });
    await this.ctx.storage.put('subscription', { ...given, subject: url.origin });
    return new Response(null, { status: 204 });
  }

  /** @param {WebSocket} ws @param {string | ArrayBuffer} message */
  async webSocketMessage(ws, message) {
    const role = this.roleOf(ws);
    if (!role) return;
    if (typeof message === 'string') {
      await this.note(role, ws, message);
      return;
    }
    forward(role, ws, message, (r) => this.ctx.getWebSockets(r), this.rates, Date.now());
  }

  /**
   * A word of text from a socket: a phone says whether it is showing the app,
   * a desktop that something happened a sleeping phone should hear of.
   * @param {'desktop' | 'phone'} role
   * @param {WebSocket} ws
   * @param {string} text
   */
  async note(role, ws, text) {
    if (!withinRate(ws, this.rates, Date.now())) {
      ws.close(CLOSE_RATE, 'too many frames');
      return;
    }
    const note = readNote(role, text);
    if (note?.note === 'ping') {
      ws.send('pong');
      return;
    }
    if (role === 'phone') {
      const said = note?.note === 'visible' ? { visible: note.visible } : {};
      ws.serializeAttachment({ ...ws.deserializeAttachment(), ...said, heard: Date.now() });
    }
    if (note?.note === 'notify') await this.wake(note.kind);
  }

  /** @param {string} kind */
  async wake(kind) {
    /** @type {{ endpoint: string, p256dh: string, auth: string, kinds: string[], subject: string } | undefined} */
    const subscription = await this.ctx.storage.get('subscription');
    /** @type {Record<string, number>} */
    const last = (await this.ctx.storage.get('last')) ?? {};
    const now = Date.now();
    const looking = this.ctx.getWebSockets('phone').map((ws) => isLooking(ws.deserializeAttachment(), now));
    if (!subscription || !shouldPush(subscription, kind, looking, last[kind], now)) return;
    last[kind] = now;
    await this.ctx.storage.put('last', last);
    let status = 0;
    try {
      status = await send(subscription, await this.vapid(), { kind }, { fetch, now: Math.floor(now / 1000), subject: subscription.subject });
    } catch {
      // The push service did not answer; the next event tries again.
    }
    // What the phone shows as the last push, since a refusal has no other place to be seen.
    await this.ctx.storage.put('sent', { kind, status, at: now });
    // A subscription the service no longer knows is gone for good.
    if (status === 404 || status === 410) await this.ctx.storage.delete('subscription');
  }

  /** @param {WebSocket} ws */
  async webSocketClose(ws) {
    this.rates.delete(ws);
    const role = this.roleOf(ws);
    if (role) leave(role, ws, (r) => this.ctx.getWebSockets(r));
    ws.close(1000, 'bye');
  }

  /** @param {WebSocket} ws */
  async webSocketError(ws) {
    await this.webSocketClose(ws);
  }

  /** @param {WebSocket} ws */
  roleOf(ws) {
    const [tag] = this.ctx.getTags(ws);
    return tag === 'desktop' || tag === 'phone' ? tag : undefined;
  }
}
