/**
 * The only place that stores where someone lives or travels. It stays in this
 * browser. The server receives stop IDs, never which place they stand for.
 */

/** Each place is a list of stops, as buses use different sides of a street. */
export interface SavedPlaces {
  home: string[];
  gym: string[];
  favourites: string[];
}

export const NO_PLACES: SavedPlaces = { home: [], gym: [], favourites: [] };

const STORAGE_NAME = 'route90.places';

export function loadPlaces(): SavedPlaces {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(STORAGE_NAME) ?? 'null');
    if (typeof saved !== 'object' || saved === null) return NO_PLACES;
    const { home, gym, favourites } = saved as Record<string, unknown>;
    return { home: stopIds(home), gym: stopIds(gym), favourites: stopIds(favourites) };
  } catch {
    // Storage can be blocked or hold something unreadable.
    return NO_PLACES;
  }
}

/** Returns whether the browser accepted it. */
export function savePlaces(places: SavedPlaces): boolean {
  try {
    localStorage.setItem(STORAGE_NAME, JSON.stringify(places));
    return true;
  } catch {
    return false;
  }
}

const stopIds = (value: unknown): string[] =>
  Array.isArray(value) ? value.filter((id): id is string => typeof id === 'string') : [];
