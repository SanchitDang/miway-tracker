import { useCallback, useState } from 'react';

import { type SavedPlaces, loadPlaces, savePlaces } from '../services/savedPlaces';

export function useSavedPlaces() {
  const [places, setPlaces] = useState(loadPlaces);

  /** Changes nothing on screen unless the browser stored it. */
  const update = useCallback((next: SavedPlaces): boolean => {
    const saved = savePlaces(next);
    if (saved) setPlaces(next);
    return saved;
  }, []);

  return { places, update };
}
