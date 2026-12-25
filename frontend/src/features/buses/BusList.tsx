import type { Vehicle } from '../../types/api';
import { branchNames, busNumber, motionText } from '../../utils/live';
import { formatAge } from '../../utils/time';

interface Props {
  vehicles: Vehicle[];
  onSelect: (id: string) => void;
}

export function BusList({ vehicles, onSelect }: Props) {
  return (
    <ul className="rows">
      {vehicles.map((vehicle) => (
        <li key={vehicle.id}>
          <button
            type="button"
            className="row"
            data-branch={vehicle.branch}
            onClick={() => {
              onSelect(vehicle.id);
            }}
          >
            <span className="row-lead">{busNumber(vehicle)}</span>
            <span className="row-text">
              <strong>{branchNames[vehicle.branch]}</strong>
              <span>
                {motionText(vehicle)}
                {vehicle.nearestStop && `, near ${vehicle.nearestStop.name}`}
              </span>
              <span className={vehicle.freshness === 'live' ? undefined : 'late'}>
                {vehicle.ageSeconds === null
                  ? 'Report time unknown'
                  : `Reported ${formatAge(vehicle.ageSeconds)}`}
              </span>
            </span>
          </button>
        </li>
      ))}
    </ul>
  );
}
