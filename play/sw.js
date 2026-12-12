/* Service worker of the quiz: makes the published site installable as an app
   and keeps it usable offline. The shell is precached, the 350 banners (20.8 MB)
   are cached the first time they are shown.
   Raise CACHE after a change to the shell, so that phones pick up the new files. */
const CACHE = 'grundkenntnistest-zurich-v2';
const SHELL = [
  './',
  'index.html',
  'manifest.webmanifest',
  'game.css',
  'game.js',
  'pages.js',
  'explain.js',
  'banners.js',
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

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches.open(CACHE)
      .then((cache) => cache.addAll(SHELL))
      .then(() => self.skipWaiting())
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches.keys()
      .then((keys) => Promise.all(keys.filter((key) => key !== CACHE).map((key) => caches.delete(key))))
      .then(() => self.clients.claim())
  );
});

function keep(request, response) {
  if (response.ok) {
    const copy = response.clone();
    caches.open(CACHE).then((cache) => cache.put(request, copy));
  }
  return response;
}

self.addEventListener('fetch', (event) => {
  const request = event.request;
  if (request.method !== 'GET' || new URL(request.url).origin !== self.location.origin) return;
  if (request.destination === 'image') {
    /* Banners and pictures: from the cache if they are there, otherwise from the network. */
    event.respondWith(
      caches.match(request).then((hit) => hit || fetch(request).then((response) => keep(request, response)))
    );
  } else {
    /* Everything else: network first, so that a new version arrives at once;
       without a connection from the cache. */
    event.respondWith(
      fetch(request)
        .then((response) => keep(request, response))
        .catch(() => caches.match(request).then((hit) => hit || (request.mode === 'navigate' ? caches.match('index.html') : undefined)))
    );
  }
});
