// Keeps the app's own files so it opens without a network. The relay's
// sockets are never cached, and a new version waits until the page asks for it.

const worker = /** @type {ServiceWorkerGlobalScope} */ (/** @type {unknown} */ (self));
const CACHE = 'vortex-remote-v50';
const FILES = [
  '/',
  '/style.css',
  '/theme-init.js',
  '/app.js',
  '/channel.js',
  '/state.js',
  '/theme.js',
  '/md.js',
  '/pictures.js',
  '/uploads.js',
  '/scan.js',
  '/invite.js',
  '/sheet-drag.js',
  '/jsqr.js',
  '/notify.js',
  '/views.js',
  '/pages.js',
  '/git.js',
  '/icons.svg',
  '/manifest.webmanifest',
  '/icon.svg',
  '/icon-small.svg',
  '/apple-touch-icon.png',
  '/badge-96.png',
  '/icon-192.png',
  '/icon-512.png',
  '/icon-maskable-512.png',
];

worker.addEventListener('install', (event) => {
  event.waitUntil(caches.open(CACHE).then((cache) => cache.addAll(FILES)));
});

worker.addEventListener('activate', (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((names) => Promise.all(names.filter((name) => name !== CACHE).map((name) => caches.delete(name))))
      .then(() => worker.clients.claim()),
  );
});

// What the relay sends is the kind of event and nothing more (web/src/push.js),
// and every push shows a notification: an iPhone drops a subscription whose
// pushes show none.
const WORDS = {
  ask: 'An agent is waiting for you.',
  done: 'A turn has ended.',
};

worker.addEventListener('push', (event) => {
  /** @type {{ kind?: string }} */
  let message = {};
  try {
    message = event.data?.json() ?? {};
  } catch {
    // A push that does not read still says that Vortex wants the person.
  }
  const kind = message.kind === 'ask' || message.kind === 'done' ? message.kind : 'ask';
  event.waitUntil(
    worker.registration.showNotification('Vortex', {
      body: WORDS[kind],
      tag: kind,
      icon: '/icon-192.png',
      badge: '/badge-96.png',
    }),
  );
});

worker.addEventListener('notificationclick', (event) => {
  event.notification.close();
  event.waitUntil(
    worker.clients.matchAll({ type: 'window', includeUncontrolled: true }).then((open) => {
      const there = open[0];
      return there ? there.focus() : worker.clients.openWindow('/');
    }),
  );
});

worker.addEventListener('message', (event) => {
  if (event.data === 'skip-waiting') worker.skipWaiting();
});

// Network first, so a changed file reaches the phone at once; the copy kept
// is for when there is no network.
worker.addEventListener('fetch', (event) => {
  const url = new URL(event.request.url);
  if (event.request.method !== 'GET' || url.origin !== worker.location.origin || url.pathname.startsWith('/room/')) return;
  event.respondWith(
    fetch(event.request)
      .then((response) => {
        const copy = response.clone();
        if (response.ok) caches.open(CACHE).then((cache) => cache.put(event.request, copy));
        return response;
      })
      .catch(() => caches.match(event.request, { ignoreSearch: true }).then((hit) => hit ?? Response.error())),
  );
});
