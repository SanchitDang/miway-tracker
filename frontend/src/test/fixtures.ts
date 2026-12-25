import type {
  Call,
  Departure,
  DeparturesResponse,
  JourneysResponse,
  Ride,
  RouteResponse,
  Vehicle,
} from '../types/api';

/** Thursday 24 December 2026, 12:00 in Toronto. */
export const NOON = Date.parse('2026-12-24T12:00:00-05:00');

export const vehicle = (changes: Partial<Vehicle> = {}): Vehicle => ({
  id: '4458',
  label: '2458',
  tripId: 't1',
  headsign: '90 E Copenhagen To Meadowvale',
  branch: 'copenhagen',
  latitude: 43.59,
  longitude: -79.75,
  bearing: 180,
  speedKmh: 42,
  motion: 'moving',
  freshness: 'live',
  reportedAt: '2026-12-24T11:59:50-05:00',
  ageSeconds: 10,
  nearestStop: { id: '2274', name: 'Copenhagen Rd', meters: 40 },
  straightLineMetersToMeadowvale: 1240,
  routeMetersToMeadowvale: null,
  meadowvaleArrival: null,
  ...changes,
});

export const vehicles = (list: Vehicle[]) => ({
  feedStatus: 'ok' as const,
  feedPublishedAt: '2026-12-24T11:59:55-05:00',
  staleAfterSeconds: 90,
  expiresAfterSeconds: 300,
  expiredCount: 0,
  vehicles: list,
});

export const departure = (changes: Partial<Departure> = {}): Departure => ({
  tripId: 't1',
  headsign: '90 W Terragar To Meadowvale',
  branch: 'terragar',
  serviceDate: '2026-12-24',
  scheduledDeparture: '2026-12-24T12:10:00-05:00',
  predictedDeparture: null,
  estimateSource: null,
  status: 'scheduled',
  vehicle: null,
  ...changes,
});

const stop = { id: '2244', name: 'Platform B', latitude: 43.58, longitude: -79.76 };

export const departures = (changes: Partial<DeparturesResponse> = {}): DeparturesResponse => ({
  stop,
  date: '2026-12-24',
  serviceStatus: 'scheduled',
  nextServiceDate: '2026-12-28',
  predictionsStatus: 'ok',
  departures: [departure()],
  ...changes,
});

export const route: RouteResponse = {
  shortName: '90',
  longName: 'Terragar-Copenhagen Loop',
  scheduleValidFrom: '2026-11-17',
  scheduleValidTo: '2027-02-21',
  terminalStopId: '2244',
  stops: [
    { ...stop, branches: ['terragar', 'copenhagen'] },
    { ...stop, id: '2274', name: 'Copenhagen Rd', branches: ['copenhagen'] },
    { ...stop, id: '4531', name: 'Rosehurst Dr', latitude: 43.57, branches: ['terragar'] },
    { ...stop, id: '2208', name: 'Canberra Rd', latitude: 43.6, branches: ['copenhagen'] },
    // Across the street from the one before, about 22 m away.
    { ...stop, id: '2281', name: 'Canberra Rd', latitude: 43.6002, branches: ['copenhagen'] },
  ],
  shapes: [],
};

/** A stop at a time today, such as "12:18", with no live time. */
export const call = (
  id: string,
  name: string,
  clock: string,
  changes: Partial<Call> = {},
): Call => ({
  stop: { ...stop, id, name },
  scheduledTime: `2026-12-24T${clock}:00-05:00`,
  estimatedTime: null,
  estimateSource: null,
  status: 'scheduled',
  ...changes,
});

export const homeRide = (changes: Partial<Ride> = {}): Ride => ({
  tripId: 't1',
  headsign: '90 W Terragar To Meadowvale',
  branch: 'terragar',
  vehicle: null,
  board: call('4531', 'Rosehurst Dr', '12:18'),
  alight: call('6002', 'Drop Off', '12:30'),
  ...changes,
});

export const gymRide = (changes: Partial<Ride> = {}): Ride => ({
  tripId: 't2',
  headsign: '90 E Copenhagen To Meadowvale',
  branch: 'copenhagen',
  vehicle: null,
  board: call('2244', 'Platform B', '12:35'),
  alight: call('2208', 'Canberra Rd', '12:44'),
  ...changes,
});

export const journeys = (changes: Partial<JourneysResponse> = {}): JourneysResponse => ({
  date: '2026-12-24',
  serviceStatus: 'scheduled',
  nextServiceDate: '2026-12-28',
  predictionsStatus: 'ok',
  journeys: [{ transfer: 'stay_onboard', rides: [homeRide(), gymRide()] }],
  canceledDepartures: [],
  ...changes,
});
