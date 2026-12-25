import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

import { App } from './App';
import { NOON, departures, route, vehicle, vehicles } from './test/fixtures';

// Leaflet needs a real browser to draw. The map is checked by eye instead.
vi.mock('./map/RouteMap', () => ({ RouteMap: () => null }));

let online: boolean;
let requests: string[];
let buses = [vehicle()];

beforeEach(() => {
  vi.useFakeTimers({ now: NOON });
  online = true;
  requests = [];
  buses = [vehicle(), vehicle({ id: '9', label: '2009', branch: 'terragar' })];
  vi.stubGlobal('fetch', (url: string) => {
    requests.push(url);
    if (!online) return Promise.reject(new TypeError('Failed to fetch'));
    const body = url.endsWith('/routes/90')
      ? route
      : url.endsWith('/vehicles')
        ? vehicles(buses)
        : url.includes('/departures')
          ? departures()
          : { id: 't1', shapeId: 's1' };
    return Promise.resolve(Response.json(body));
  });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const pass = (seconds: number) => act(() => vi.advanceTimersByTimeAsync(seconds * 1000));
const page = () => document.body.textContent;
const vehicleRequests = () => requests.filter((url) => url.endsWith('/vehicles')).length;

async function open() {
  render(<App />);
  await pass(0);
  await pass(0);
}

it('shows live buses and the next departures from Meadowvale', async () => {
  await open();
  expect(page()).toContain('2458');
  expect(page()).toContain('Moving at 42 km/h, near Copenhagen Rd');
  expect(page()).toContain('Scheduled 12:10 p.m.');
  expect(screen.getByRole('status').textContent).toBe('Live');
});

it('filters buses by branch', async () => {
  await open();
  fireEvent.click(screen.getByRole('button', { name: 'Terragar' }));
  expect(page()).toContain('2009');
  expect(page()).not.toContain('2458');
});

it('opens a bus, then a stop', async () => {
  await open();
  fireEvent.click(screen.getByRole('button', { name: /2458/ }));
  expect(screen.getByRole('heading', { name: 'Bus 2458' })).toBe(document.activeElement);
  expect(page()).toContain('1.2 km in a straight line');

  fireEvent.click(screen.getByRole('button', { name: 'Close' }));
  fireEvent.change(screen.getByRole('combobox'), { target: { value: '2274' } });
  await pass(0);
  expect(screen.getByRole('heading', { name: 'Copenhagen Rd' })).toBeDefined();
  expect(requests.at(-1)).toContain('/stops/2274/departures');
});

it('says so when a selected bus stops reporting', async () => {
  await open();
  fireEvent.click(screen.getByRole('button', { name: /2458/ }));
  buses = [];
  await pass(15);
  expect(page()).toContain('This bus is no longer reporting');
});

it('says so when no bus is reporting', async () => {
  buses = [];
  await open();
  expect(page()).toContain('No buses are reporting right now');
});

it('stops calling buses live after the connection is lost', async () => {
  await open();
  online = false;
  await pass(100);
  expect(screen.getByRole('status').textContent).toBe('Live buses unavailable');
  expect(page()).toContain('Last known position');
  expect(page()).not.toContain('km/h');
  await pass(250);
  expect(page()).not.toContain('2458');
  expect(page()).toContain("Live buses didn't load");

  online = true;
  fireEvent.click(screen.getByRole('button', { name: 'Refresh now' }));
  await pass(0);
  expect(page()).toContain('2458');
});

it('pauses in the background and catches up on return', async () => {
  await open();
  const hidden = vi.spyOn(document, 'hidden', 'get').mockReturnValue(true);
  document.dispatchEvent(new Event('visibilitychange'));
  const before = vehicleRequests();
  await pass(120);
  expect(vehicleRequests()).toBe(before);

  hidden.mockReturnValue(false);
  document.dispatchEvent(new Event('visibilitychange'));
  await pass(0);
  expect(vehicleRequests()).toBe(before + 1);
});
