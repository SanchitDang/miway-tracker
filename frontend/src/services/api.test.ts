import { expect, it, vi } from 'vitest';

import { fetchVehicles } from './api';

const answer = (body: string, status: number) => {
  vi.stubGlobal('fetch', () => Promise.resolve(new Response(body, { status })));
  return fetchVehicles(new AbortController().signal);
};

it("passes on the server's own error", async () => {
  const body = { error: { code: 'LIVE_UNAVAILABLE', message: 'Not right now.', retryable: true } };
  await expect(answer(JSON.stringify(body), 503)).rejects.toMatchObject({
    code: 'LIVE_UNAVAILABLE',
    message: 'Not right now.',
  });
});

it.each([
  ['an HTML error page', '<html></html>', 502],
  ['HTML in place of data', '<html></html>', 200],
])('handles %s', async (_name, body, status) => {
  await expect(answer(body, status)).rejects.toMatchObject({ code: 'BAD_RESPONSE' });
});

it('reports a lost connection', async () => {
  vi.stubGlobal('fetch', () => Promise.reject(new TypeError('Failed to fetch')));
  await expect(fetchVehicles(new AbortController().signal)).rejects.toMatchObject({
    code: 'OFFLINE',
  });
});
