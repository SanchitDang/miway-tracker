import type { Departure, DeparturesResponse } from '../../types/api';
import { branchNames, busNumber } from '../../utils/live';
import { formatDate, formatTime, minutesUntil } from '../../utils/time';

interface Props {
  response: DeparturesResponse;
  now: number;
}

export function DepartureList({ response, now }: Props) {
  const { departures, predictionsStatus } = response;
  if (departures.length === 0) return <NoDepartures response={response} />;
  return (
    <>
      {predictionsStatus !== null && predictionsStatus !== 'ok' && (
        <p className="warning">
          {predictionsStatus === 'delayed'
            ? 'Live predictions are delayed and may be out of date.'
            : 'Live predictions are unavailable. These are scheduled times.'}
        </p>
      )}
      <ul className="rows">
        {departures.map((departure) => (
          <li
            key={`${departure.serviceDate}-${departure.tripId}`}
            className="row"
            data-branch={departure.branch}
          >
            <Countdown departure={departure} now={now} />
            <span className="row-text">
              <strong>{branchNames[departure.branch]}</strong>
              <Timing departure={departure} />
              {departure.vehicle && <span>Bus {busNumber(departure.vehicle)}</span>}
            </span>
          </li>
        ))}
      </ul>
    </>
  );
}

function Countdown({ departure, now }: { departure: Departure; now: number }) {
  const expected = departure.predictedDeparture ?? departure.scheduledDeparture;
  const minutes = minutesUntil(expected, now);
  if (departure.status === 'canceled') return <span className="row-lead canceled">Cancelled</span>;
  if (departure.status === 'due' || minutes < 1) return <span className="row-lead">Due</span>;
  if (minutes >= 60) return <span className="row-lead clock">{formatTime(expected)}</span>;
  return (
    <span className="row-lead">
      {minutes}
      <small> min</small>
    </span>
  );
}

function Timing({ departure }: { departure: Departure }) {
  const scheduled = formatTime(departure.scheduledDeparture);
  if (departure.status === 'canceled') return <span>Was scheduled for {scheduled}</span>;
  if (departure.predictedDeparture === null)
    return <span>Scheduled {scheduled}, no live time</span>;

  // Compare the minutes as shown, so the difference always adds up on screen.
  const minute = (time: string) => Math.floor(Date.parse(time) / 60_000);
  const minutes = minute(departure.predictedDeparture) - minute(departure.scheduledDeparture);
  const estimate = `Estimated ${formatTime(departure.predictedDeparture)}`;
  if (minutes === 0) return <span>{estimate}, on time</span>;
  return (
    <>
      <span>
        {estimate}, scheduled {scheduled}
      </span>
      <span className="late">{minutes > 0 ? `${minutes} min late` : `${-minutes} min early`}</span>
    </>
  );
}

function NoDepartures({ response }: { response: DeparturesResponse }) {
  const reasons = {
    scheduled: 'No more departures today',
    ended: 'No more departures today',
    no_service: 'No service from this stop today',
    unknown: "Today's schedule has not been published",
  };
  return (
    <div className="notice">
      <p className="notice-title">{reasons[response.serviceStatus]}</p>
      {response.nextServiceDate && (
        <p>The next departures are on {formatDate(response.nextServiceDate)}.</p>
      )}
    </div>
  );
}
