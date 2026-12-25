/** The backend's response types. Keep in step with backend/src/api. */

export type Branch = 'terragar' | 'copenhagen' | 'other';
export type Freshness = 'live' | 'stale' | 'expired' | 'unknown';
export type FeedStatus = 'ok' | 'delayed' | 'unavailable';

export interface StopSummary {
  id: string;
  name: string;
  latitude: number;
  longitude: number;
}

export interface RouteStop extends StopSummary {
  branches: Branch[];
}

export interface RouteShape {
  id: string;
  branch: Branch;
  points: [latitude: number, longitude: number][];
}

export interface RouteResponse {
  shortName: string;
  longName: string;
  scheduleValidFrom: string;
  scheduleValidTo: string;
  terminalStopId: string | null;
  stops: RouteStop[];
  shapes: RouteShape[];
}

export interface Vehicle {
  id: string;
  label: string | null;
  tripId: string | null;
  headsign: string | null;
  branch: Branch;
  latitude: number;
  longitude: number;
  bearing: number | null;
  speedKmh: number | null;
  motion: 'moving' | 'stopped' | 'unknown';
  freshness: Freshness;
  reportedAt: string | null;
  ageSeconds: number | null;
  nearestStop: { id: string; name: string; meters: number } | null;
  straightLineMetersToMeadowvale: number | null;
}

export interface VehiclesResponse {
  feedStatus: FeedStatus;
  feedPublishedAt: string | null;
  staleAfterSeconds: number;
  expiresAfterSeconds: number;
  expiredCount: number;
  vehicles: Vehicle[];
}

export interface Departure {
  tripId: string;
  headsign: string;
  branch: Branch;
  serviceDate: string;
  scheduledDeparture: string;
  predictedDeparture: string | null;
  status: 'scheduled' | 'predicted' | 'due' | 'departed' | 'canceled';
  vehicle: { id: string; label: string | null; freshness: Freshness } | null;
}

export interface DeparturesResponse {
  stop: StopSummary;
  date: string;
  serviceStatus: 'scheduled' | 'ended' | 'no_service' | 'unknown';
  nextServiceDate: string | null;
  predictionsStatus: FeedStatus | null;
  departures: Departure[];
}

export interface TripResponse {
  id: string;
  shapeId: string | null;
}
