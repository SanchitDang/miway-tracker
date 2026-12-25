import type { FeedStatus, ServiceStatus } from '../types/api';
import { formatDate } from '../utils/time';

export function PredictionsWarning({ status }: { status: FeedStatus | null }) {
  if (status === null || status === 'ok') return null;
  return (
    <p className="warning">
      {status === 'delayed'
        ? 'Live predictions are delayed and may be out of date.'
        : 'Live predictions are unavailable. These are scheduled times.'}
    </p>
  );
}

interface Props {
  serviceStatus: ServiceStatus;
  nextServiceDate: string | null;
  /** A bus can still leave a stop when no trip through it can be finished. */
  noun?: 'departures' | 'trips';
}

export function NoDepartures({ serviceStatus, nextServiceDate, noun = 'departures' }: Props) {
  const reasons: Record<ServiceStatus, string> = {
    scheduled: `No more ${noun} today`,
    ended: `No more ${noun} today`,
    no_service: 'No service from this stop today',
    unknown: "Today's schedule has not been published",
  };
  return (
    <div className="notice">
      <p className="notice-title">{reasons[serviceStatus]}</p>
      {nextServiceDate && (
        <p>
          The next {noun} are on {formatDate(nextServiceDate)}.
        </p>
      )}
    </div>
  );
}
