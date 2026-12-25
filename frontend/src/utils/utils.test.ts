import { describe, expect, it } from 'vitest';

import { NOON, vehicle, vehicles } from '../test/fixtures';
import { directionsUrl } from './googleMaps';
import { agedVehicles, formatDistance, motionText } from './live';
import { formatAge, formatDate, formatTime, minutesUntil } from './time';

describe('agedVehicles', () => {
  const after = (seconds: number, bus = vehicle()) =>
    agedVehicles(vehicles([bus]), NOON, NOON + seconds * 1000)[0];

  it('ages a report between downloads', () => {
    expect(after(5)).toMatchObject({ ageSeconds: 15, freshness: 'live', speedKmh: 42 });
  });

  it('turns a live bus stale and drops what its old speed said', () => {
    expect(after(80)?.freshness).toBe('live');
    expect(after(81)).toMatchObject({ freshness: 'stale', motion: 'unknown', speedKmh: null });
  });

  it('removes a bus once its report has expired', () => {
    expect(after(290)).toBeDefined();
    expect(after(291)).toBeUndefined();
  });

  it('never calls a bus without a report time live', () => {
    const bus = vehicle({ ageSeconds: null, freshness: 'unknown' });
    expect(after(5, bus)?.freshness).toBe('unknown');
    expect(after(301, bus)).toBeUndefined();
  });

  it('ignores a device clock that jumps back', () => {
    expect(after(-3600)?.ageSeconds).toBe(10);
  });
});

describe('formatting', () => {
  it('shows Toronto time whatever zone the device is in', () => {
    expect(formatTime('2026-12-24T23:35:00-05:00')).toBe('11:35 p.m.');
    expect(formatDate('2026-12-28')).toBe('Monday, December 28');
  });

  it('never rounds waiting time up', () => {
    expect(minutesUntil('2026-12-24T12:04:59-05:00', NOON)).toBe(4);
  });

  it('describes ages and distances', () => {
    expect([formatAge(9.7), formatAge(59), formatAge(119)]).toEqual([
      '9 sec ago',
      '59 sec ago',
      '1 min ago',
    ]);
    expect([formatDistance(44), formatDistance(1240)]).toEqual(['40 m', '1.2 km']);
  });

  it('keeps "stopped" and "unknown" apart', () => {
    expect(motionText(vehicle({ motion: 'stopped' }))).toBe('Stopped');
    expect(motionText(vehicle({ motion: 'unknown' }))).toBe('Movement unknown');
    expect(motionText(vehicle({ speedKmh: null }))).toBe('Moving');
  });

  it('builds a Google Maps link', () => {
    expect(directionsUrl(vehicle())).toBe(
      'https://www.google.com/maps/dir/?api=1&destination=43.59,-79.75',
    );
  });
});
