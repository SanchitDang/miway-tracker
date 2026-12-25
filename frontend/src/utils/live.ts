import type { Branch, Vehicle, VehiclesResponse } from '../types/api';

/**
 * Brings positions up to date with the time passed since they arrived. Without
 * this, a phone that loses its connection would keep showing "live" buses.
 */
export function agedVehicles(
  response: VehiclesResponse,
  receivedAt: number,
  now: number,
): Vehicle[] {
  const elapsed = Math.max(0, (now - receivedAt) / 1000);
  return response.vehicles.flatMap((vehicle) => {
    // Without a report time, the only known age is the time since it arrived.
    const age = (vehicle.ageSeconds ?? 0) + elapsed;
    if (age > response.expiresAfterSeconds) return [];
    if (vehicle.ageSeconds === null) return [vehicle];
    if (age <= response.staleAfterSeconds) return [{ ...vehicle, ageSeconds: age }];
    return [{ ...vehicle, ageSeconds: age, freshness: 'stale', motion: 'unknown', speedKmh: null }];
  });
}

export const busNumber = (vehicle: { id: string; label: string | null }) =>
  vehicle.label ?? vehicle.id;

export const branchNames: Record<Branch, string> = {
  terragar: 'Terragar',
  copenhagen: 'Copenhagen',
  other: 'Route 90',
};

export function motionText(vehicle: Vehicle): string {
  if (vehicle.freshness === 'stale') return 'Last known position';
  if (vehicle.motion === 'stopped') return 'Stopped';
  if (vehicle.motion === 'unknown') return 'Movement unknown';
  return vehicle.speedKmh === null ? 'Moving' : `Moving at ${vehicle.speedKmh} km/h`;
}

/** Turns "90 W Terragar To Meadowvale" into "90W Terragar". */
export const shortHeadsign = (headsign: string) =>
  headsign.replace(/^(\d+) ([NSEW]) /i, '$1$2 ').replace(/ to meadowvale$/i, '');

export function formatDistance(meters: number): string {
  if (meters < 1000) return `${Math.round(meters / 10) * 10} m`;
  return `${(meters / 1000).toFixed(1)} km`;
}
