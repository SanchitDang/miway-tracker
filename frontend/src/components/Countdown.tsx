import type { CallStatus } from '../types/api';
import { formatTime, minutesUntil } from '../utils/time';

interface Props {
  /** The estimated time, or the scheduled one without an estimate. */
  expected: string;
  status: CallStatus;
  now: number;
}

export function Countdown({ expected, status, now }: Props) {
  const minutes = minutesUntil(expected, now);
  if (status === 'canceled') return <span className="row-lead canceled">Cancelled</span>;
  if (status === 'due' || minutes < 1) return <span className="row-lead">Due</span>;
  if (minutes >= 60) return <span className="row-lead clock">{formatTime(expected)}</span>;
  return (
    <span className="row-lead">
      {minutes}
      <small> min</small>
    </span>
  );
}
