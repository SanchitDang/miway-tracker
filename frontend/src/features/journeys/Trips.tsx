import { useCallback, useState } from 'react';

import { Countdown } from '../../components/Countdown';
import { Loading } from '../../components/Loading';
import { Notice } from '../../components/Notice';
import { type Polled, usePolling } from '../../hooks/usePolling';
import { fetchJourneys } from '../../services/api';
import type { SavedPlaces } from '../../services/savedPlaces';
import type { JourneysResponse } from '../../types/api';
import { JourneyDetails, expected } from './JourneyDetails';

const REFRESH_MS = 15_000;
/** After this long without an answer, the countdowns can't be trusted. */
const TOO_OLD_MS = 5 * 60_000;

interface Props {
  places: SavedPlaces;
  now: number;
  onEdit: () => void;
  onSelectBus: (id: string) => void;
  onSelectStop: (id: string) => void;
}

/** Give this a `key` of the places, so old times never show for new stops. */
export function Trips({ places, now, onEdit, onSelectBus, onSelectStop }: Props) {
  const { home, gym } = places;
  const directions = [
    { name: 'Home to Gym', trips: useJourneys(home, gym, now) },
    { name: 'Gym to Home', trips: useJourneys(gym, home, now) },
  ] as const;
  const [chosen, setChosen] = useState<0 | 1>(0);
  const { data, error, refresh } = directions[chosen].trips;

  return (
    <section>
      <div className="panel-heading">
        <h2>Your trips</h2>
        <button type="button" className="button" onClick={onEdit}>
          Change stops
        </button>
      </div>
      <div className="trip-cards" role="group" aria-label="Trip to show">
        {directions.map(({ name, trips }, index) => (
          <button
            key={name}
            type="button"
            className="trip-card"
            aria-pressed={index === chosen}
            onClick={() => {
              setChosen(index === 0 ? 0 : 1);
            }}
          >
            <span>{name}</span>
            <NextBoarding response={trips.data} now={now} />
          </button>
        ))}
      </div>
      {data ? (
        <>
          {error && <p className="warning">Not updating. {error.message}</p>}
          <JourneyDetails
            response={data}
            now={now}
            onSelectBus={onSelectBus}
            onSelectStop={onSelectStop}
          />
        </>
      ) : error ? (
        <Notice title="Your trips didn't load" onRetry={refresh}>
          {error.message}
        </Notice>
      ) : (
        <Loading title="Finding your next bus" />
      )}
    </section>
  );
}

function NextBoarding({ response, now }: { response: JourneysResponse | null; now: number }) {
  const board = response?.journeys[0]?.rides[0].board;
  if (board) return <Countdown expected={expected(board)} status={board.status} now={now} />;
  return <span className="row-lead clock">{response ? 'No bus today' : '–'}</span>;
}

function useJourneys(from: string[], to: string[], now: number): Polled<JourneysResponse> {
  const load = useCallback((signal: AbortSignal) => fetchJourneys(from, to, signal), [from, to]);
  const polled = usePolling(load, REFRESH_MS);
  const usable = polled.receivedAt !== null && now - polled.receivedAt < TOO_OLD_MS;
  return usable ? polled : { ...polled, data: null };
}
