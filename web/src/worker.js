import { DurableObject } from 'cloudflare:workers';
import { forward, isRole, join, leave } from './relay.js';

/** A room's name: 16 random bytes, base64url without padding. */
const ROOM = /^[A-Za-z0-9_-]{22}$/;

/** @typedef {{ ROOM: DurableObjectNamespace, ASSETS: Fetcher }} Env */

export default {
  /** @param {Request} request @param {Env} env */
  async fetch(request, env) {
    const url = new URL(request.url);
    const match = /^\/room\/([^/]+)$/.exec(url.pathname);
    if (!match) return withSecurityHeaders(await env.ASSETS.fetch(request), url);
    const role = url.searchParams.get('role') ?? '';
    if (!ROOM.test(match[1]) || !isRole(role)) {
      return new Response('Not found', { status: 404 });
    }
    if (request.headers.get('Upgrade') !== 'websocket') {
      return new Response('Expected a WebSocket', { status: 426 });
    }
    return env.ROOM.get(env.ROOM.idFromName(match[1])).fetch(request);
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
    `default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; ` +
      `manifest-src 'self'; connect-src ${connectSource(url)}; ` +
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
    const role = /** @type {'desktop' | 'phone'} */ (new URL(request.url).searchParams.get('role'));
    const [client, server] = Object.values(new WebSocketPair());
    const before = this.ctx.getWebSockets(role);
    this.ctx.acceptWebSocket(server, [role]);
    join(role, server, before, (r) => this.ctx.getWebSockets(r));
    return new Response(null, { status: 101, webSocket: client });
  }

  /** @param {WebSocket} ws @param {string | ArrayBuffer} message */
  async webSocketMessage(ws, message) {
    const role = this.roleOf(ws);
    if (role) forward(role, ws, message, (r) => this.ctx.getWebSockets(r), this.rates, Date.now());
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
