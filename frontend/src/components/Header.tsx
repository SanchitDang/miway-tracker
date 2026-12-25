import type { Polled } from '../hooks/usePolling';
import type { VehiclesResponse } from '../types/api';
import { formatTimeWithSeconds } from '../utils/time';

interface Props {
  live: Polled<VehiclesResponse>;
  onRefresh: () => void;
}

export function Header({ live, onRefresh }: Props) {
  const { tone, text } = describe(live);
  return (
    <header className="header">
      <span className="route-number" aria-hidden="true">
        90
      </span>
      <div className="header-text">
        <h1>
          <span className="visually-hidden">Route 90 </span>Terragar and Copenhagen
        </h1>
        <p className="feed-status" data-tone={tone} role="status">
          {text}
        </p>
        {live.receivedAt !== null && (
          <p className="checked-at">Checked at {formatTimeWithSeconds(live.receivedAt)}</p>
        )}
      </div>
      <button
        type="button"
        className="refresh"
        aria-label="Refresh now"
        data-loading={live.loading}
        onClick={onRefresh}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M20 12a8 8 0 1 1-2.6-5.9M20 3v4.5h-4.5" />
        </svg>
      </button>
    </header>
  );
}

function describe({ data, error }: Polled<VehiclesResponse>) {
  if (error) return { tone: 'bad', text: 'Live buses unavailable' };
  if (!data) return { tone: 'waiting', text: 'Connecting' };
  if (data.feedStatus !== 'ok') return { tone: 'late', text: 'Live data is delayed' };
  return { tone: 'good', text: 'Live' };
}
