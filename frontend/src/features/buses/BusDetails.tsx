import { MapLinks } from '../../components/MapLinks';
import { PanelHeading } from '../../components/PanelHeading';
import type { TripResponse, Vehicle } from '../../types/api';
import {
  branchNames,
  busNumber,
  formatDistance,
  motionText,
  shortHeadsign,
} from '../../utils/live';
import { formatAge, formatTime } from '../../utils/time';

interface Props {
  vehicle: Vehicle;
  /** `null` until it loads, or if the trip is unknown. */
  trip: TripResponse | null;
  onClose: () => void;
}

export function BusDetails({ vehicle, trip, onClose }: Props) {
  const { nearestStop, meadowvaleArrival: arrival } = vehicle;
  const next = trip?.nextTrip;
  return (
    <section data-branch={vehicle.branch}>
      <PanelHeading
        title={`Bus ${busNumber(vehicle)}`}
        subtitle={vehicle.headsign ?? 'Destination not known'}
        onClose={onClose}
      />
      {vehicle.freshness !== 'live' && (
        <p className="warning">
          This position is not live. The bus has probably moved since this report.
        </p>
      )}
      <dl className="facts">
        <dt>Branch</dt>
        <dd>{branchNames[vehicle.branch]}</dd>
        <dt>Status</dt>
        <dd>{motionText(vehicle)}</dd>
        {nearestStop && (
          <>
            <dt>Nearest stop</dt>
            <dd>
              {nearestStop.name}, {formatDistance(nearestStop.meters)} away
            </dd>
          </>
        )}
        <Distance vehicle={vehicle} />
        {arrival && (
          <>
            <dt>At Meadowvale</dt>
            <dd>
              {arrival.estimatedTime === null
                ? `Scheduled ${formatTime(arrival.scheduledTime)}, no live time`
                : `Estimated ${formatTime(arrival.estimatedTime)}, scheduled ${formatTime(arrival.scheduledTime)}`}
            </dd>
          </>
        )}
        {next?.stayOnboard && (
          <>
            <dt>After that</dt>
            <dd>
              Stay onboard for {shortHeadsign(next.headsign)}, scheduled to leave at{' '}
              {formatTime(next.scheduledDeparture)}
            </dd>
          </>
        )}
        <dt>Last report</dt>
        <dd>
          {vehicle.reportedAt !== null && vehicle.ageSeconds !== null
            ? `${formatTime(vehicle.reportedAt)}, ${formatAge(vehicle.ageSeconds)}`
            : 'Time unknown'}
        </dd>
      </dl>
      <MapLinks place={vehicle} />
    </section>
  );
}

function Distance({ vehicle }: { vehicle: Vehicle }) {
  const { routeMetersToMeadowvale: route, straightLineMetersToMeadowvale: straight } = vehicle;
  if (route === null && straight === null) return null;
  return (
    <>
      <dt>{route === null ? 'From Meadowvale' : 'To Meadowvale'}</dt>
      <dd>
        {route === null
          ? `${formatDistance(straight ?? 0)} in a straight line`
          : `${formatDistance(route)} along the route`}
      </dd>
    </>
  );
}
