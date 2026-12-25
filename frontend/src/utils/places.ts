import type { RouteStop } from '../types/api';

/** Every pair of stops facing each other on Route 90 is within this distance. */
const ACROSS_THE_STREET_METERS = 60;

/** Other stops of the same branch beside this one, usually across the street. */
export function stopsBeside(stop: RouteStop, stops: RouteStop[]): RouteStop[] {
  return stops.filter(
    (other) =>
      other.id !== stop.id &&
      other.branches.some((branch) => stop.branches.includes(branch)) &&
      metersBetween(stop, other) <= ACROSS_THE_STREET_METERS,
  );
}

function metersBetween(a: RouteStop, b: RouteStop): number {
  const METERS_PER_DEGREE = 111_195;
  const north = (a.latitude - b.latitude) * METERS_PER_DEGREE;
  const east =
    (a.longitude - b.longitude) * METERS_PER_DEGREE * Math.cos((a.latitude * Math.PI) / 180);
  return Math.hypot(north, east);
}
