/* Service worker of the quiz: makes the published site installable as an app
   and keeps it usable offline. The shell, the four fonts of the shipped design
   and the twelve answer images of the picture questions are precached, the 350
   banners (20.8 MB) are cached the first time they are shown.
   Raise CACHE after a change to the shell, so that phones pick up the new files. */
const CACHE = 'grundkenntnistest-zurich-v4';

/* Only caches of this app are deleted or searched. Other apps on the same
   origin (other project pages of the same account) keep their caches, and
   their entries are never served by the quiz. */
const PREFIX = 'grundkenntnistest-zurich-';

const SHELL = [
  './',
  'index.html',
  'manifest.webmanifest',
  'game.css',
  'wasm.js',
  'host.js',
  'pages.js',
  'explain.js',
  'banners.js',
  'img-desc.js',
  'assets.js',
  'data/00-core.js',
  'data/01-demokratie-bund.js',
  'data/02-demokratie-kanton.js',
  'data/04-sozialstaat-bund-a.js',
  'data/05-sozialstaat-bund-b.js',
  'data/08-geschichte-bund-b-kanton.js',
  'data/09-geografie-bund.js',
  'data/11-kultur-bund.js',
  'assets/splash.webp',
  'assets/tell-pass.jpg',
  'assets/tell-fail.jpg',
  'assets/icon-192.png',
  'assets/icon-512.png',
  'assets/icon-maskable-512.png',
  'assets/apple-touch-icon.png'
];

/* Without these the three picture questions (cards 55, 110, 289) cannot be
   answered offline and the text is set in a substitute font.
   tools/check-content.mjs checks this list against src/data and src/assets. */
const ESSENTIAL = [
  'assets/fonts/Poppins-600.woff2',
  'assets/fonts/Poppins-800.woff2',
  'assets/fonts/ZenKakuGothicNew-500.woff2',
  'assets/fonts/ZenKakuGothicNew-700.woff2',
  'assets/source/q055_a.png',
  'assets/source/q055_b.png',
  'assets/source/q055_c.png',
  'assets/source/q055_d.png',
  'assets/source/q110_a.png',
  'assets/source/q110_b.png',
  'assets/source/q110_c.png',
  'assets/source/q110_d.png',
  'assets/source/q289_a.png',
  'assets/source/q289_b.png',
  'assets/source/q289_c.png',
  'assets/source/q289_d.png'
];

/* Path of the app inside the origin: requests outside of it are left to the browser. */
const SCOPE_PATH = new URL(self.registration.scope).pathname;

self.addEventListener('install', (event) => {
  /* The new cache is complete before the old one is touched in "activate":
     a failed download leaves the previous version in place. */
  event.waitUntil(
    caches.open(CACHE)
      .then((cache) => cache.addAll(SHELL.concat(ESSENTIAL)))
      .then(() => self.skipWaiting())
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches.keys()
      .then((keys) => Promise.all(
        keys.filter((key) => key.startsWith(PREFIX) && key !== CACHE).map((key) => caches.delete(key))
      ))
      .then(() => self.clients.claim())
  );
});

/* Stores a response in the cache of this app and keeps the worker alive until
   the write is done. */
function keep(event, request, response) {
  /* 200 only: cache.put() rejects partial (206) answers to Range requests.
     "basic" is a response of this origin; the fetch handler has already
     limited the request to this app. */
  if (response && response.status === 200 && response.type === 'basic') {
    const copy = response.clone();
    /* A failed write (quota, storage cleared) must not fail the event:
       the response is served in any case. */
    event.waitUntil(caches.open(CACHE).then((cache) => cache.put(request, copy)).catch(() => {}));
  }
  return response;
}

function matchIn(request) {
  return caches.open(CACHE).then((cache) => cache.match(request));
}

self.addEventListener('fetch', (event) => {
  const request = event.request;
  if (request.method !== 'GET') return;
  const url = new URL(request.url);
  if (url.origin !== self.location.origin || !url.pathname.startsWith(SCOPE_PATH)) return;
  if (request.destination === 'image') {
    /* Banners and pictures: from the cache of this app if they are there,
       otherwise from the network. */
    event.respondWith(
      matchIn(request).then((hit) => hit || fetch(request).then((response) => keep(event, request, response)))
    );
  } else {
    /* Everything else: network first, so that a new version arrives at once;
       without a connection from the cache of this app. */
    event.respondWith(
      fetch(request)
        .then((response) => keep(event, request, response))
        .catch(() => matchIn(request).then((hit) => {
          if (hit) return hit;
          return request.mode === 'navigate' ? matchIn('index.html') : undefined;
        }))
    );
  }
});
