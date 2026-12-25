import { Countdown } from '../../components/Countdown';
import { NoDepartures, PredictionsWarning } from '../../components/ServiceNotices';
import type { Departure, DeparturesResponse } from '../../types/api';
import { branchNames, busNumber } from '../../utils/live';
import { formatTime, lateness } from '../../utils/time';

interface Props {
  response: DeparturesResponse;
  now: number;
}

export function DepartureList({ response, now }: Props) {
  const { departures, predictionsStatus } = response;
  if (departures.length === 0) return <NoDepartures {...response} />;
  return (
    <>
      <PredictionsWarning status={predictionsStatus} />
      <ul className="rows">
        {departures.map((departure) => (
          <li
            key={`${departure.serviceDate}-${departure.tripId}`}
            className="row"
            data-branch={departure.branch}
          >
            <Countdown
              expected={departure.predictedDeparture ?? departure.scheduledDeparture}
              status={departure.status}
              now={now}
            />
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

function Timing({ departure }: { departure: Departure }) {
  const scheduled = formatTime(departure.scheduledDeparture);
  if (departure.status === 'canceled') return <span>Was scheduled for {scheduled}</span>;
  if (departure.predictedDeparture === null)
    return <span>Scheduled {scheduled}, no live time</span>;

  const estimate = `Estimated ${formatTime(departure.predictedDeparture)}`;
  const difference = lateness(departure.scheduledDeparture, departure.predictedDeparture);
  if (difference === null) return <span>{estimate}, on time</span>;
  return (
    <>
      <span>
        {estimate}, scheduled {scheduled}
      </span>
      <span className="late">{difference}</span>
    </>
  );
}
