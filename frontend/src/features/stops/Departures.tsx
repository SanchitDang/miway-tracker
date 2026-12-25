import { useCallback } from 'react';

import { Loading } from '../../components/Loading';
import { Notice } from '../../components/Notice';
import { usePolling } from '../../hooks/usePolling';
import { fetchDepartures } from '../../services/api';
import { DepartureList } from './DepartureList';

const REFRESH_MS = 15_000;
/** After this long without an answer, the countdowns can't be trusted. */
const TOO_OLD_MS = 5 * 60_000;

interface Props {
  stopId: string;
  limit: number;
  now: number;
}

/** Give this a `key` of the stop ID, so one stop's times never show for another. */
export function Departures({ stopId, limit, now }: Props) {
  const load = useCallback(
    (signal: AbortSignal) => fetchDepartures(stopId, limit, signal),
    [stopId, limit],
  );
  const { data, receivedAt, error, refresh } = usePolling(load, REFRESH_MS);
  const usable = data !== null && receivedAt !== null && now - receivedAt < TOO_OLD_MS;

  if (!usable) {
    if (!error) return <Loading title="Loading departures" />;
    return (
      <Notice title="Departures didn't load" onRetry={refresh}>
        {error.message}
      </Notice>
    );
  }
  return (
    <>
      {error && <p className="warning">Not updating. {error.message}</p>}
      <DepartureList response={data} now={now} />
    </>
  );
}
