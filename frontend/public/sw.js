/**
 * Lets the installed app open without a connection. It keeps only the app's own
 * files. Bus data is never kept, so an old position can't pass for a live one,
 * and map tiles are left to the browser as OpenStreetMap asks.
 */
const CACHE = 'app-v1';
const PAGE = '/';

/** Replaces the kept copy with the version this page belongs to. */
async function keep(response) {
  const html = await response.clone().text();
  const cache = await caches.open(CACHE);
  const old = await cache.match(PAGE);
  if (old && (await old.text()) === html) return;

  // Fetch the new files first. If one fails, the old version stays whole.
  const files = [...html.matchAll(/(?:src|href)="(\/assets\/[^"]+)"/g)].map((match) => match[1]);
  await cache.addAll(files);
  await cache.put(PAGE, response);
  for (const request of await cache.keys()) {
    const { pathname } = new URL(request.url);
    // Fonts rarely change, and the page doesn't list them.
    if (/\.(js|css)$/.test(pathname) && !files.includes(pathname)) await cache.delete(request);
  }
}

async function openPage(event) {
  try {
    const response = await fetch(event.request);
    if (response.ok) event.waitUntil(keep(response.clone()).catch(() => undefined));
    return response;
  } catch (error) {
    const kept = await caches.match(PAGE);
    if (kept) return kept;
    throw error;
  }
}

/** A file in /assets/ never changes: a new version gets a new name. */
async function openAsset(request) {
  const kept = await caches.match(request);
  if (kept) return kept;
  const response = await fetch(request);
  if (response.ok) {
    const cache = await caches.open(CACHE);
    await cache.put(request, response.clone());
  }
  return response;
}

self.addEventListener('install', (event) => {
  self.skipWaiting();
  event.waitUntil(fetch(PAGE).then(keep));
});

self.addEventListener('activate', (event) => {
  event.waitUntil(self.clients.claim());
});

self.addEventListener('fetch', (event) => {
  const { request } = event;
  const url = new URL(request.url);
  if (request.method !== 'GET' || url.origin !== self.location.origin) return;
  if (request.mode === 'navigate') event.respondWith(openPage(event));
  else if (url.pathname.startsWith('/assets/')) event.respondWith(openAsset(request));
});
