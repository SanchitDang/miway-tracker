import { MapLinks } from '../../components/MapLinks';
import { PanelHeading } from '../../components/PanelHeading';
import type { Vehicle } from '../../types/api';
import { branchNames, busNumber, formatDistance, motionText } from '../../utils/live';
import { formatAge, formatTime } from '../../utils/time';

interface Props {
  vehicle: Vehicle;
  onClose: () => void;
}

export function BusDetails({ vehicle, onClose }: Props) {
  const { nearestStop, straightLineMetersToMeadowvale: distance } = vehicle;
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
        {distance !== null && (
          <>
            <dt>From Meadowvale</dt>
            <dd>{formatDistance(distance)} in a straight line</dd>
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
