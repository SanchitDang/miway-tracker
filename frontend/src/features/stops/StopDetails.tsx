import { MapLinks } from '../../components/MapLinks';
import { PanelHeading } from '../../components/PanelHeading';
import type { RouteStop } from '../../types/api';
import { branchNames } from '../../utils/live';
import { Departures } from './Departures';

interface Props {
  stop: RouteStop;
  now: number;
  onClose: () => void;
}

export function StopDetails({ stop, now, onClose }: Props) {
  const branches = stop.branches.map((branch) => branchNames[branch]).join(' and ');
  return (
    <section>
      <PanelHeading
        title={stop.name}
        subtitle={`Stop ${stop.id}, ${branches} branch${stop.branches.length > 1 ? 'es' : ''}`}
        onClose={onClose}
      />
      <Departures stopId={stop.id} limit={6} now={now} />
      <MapLinks place={stop} />
    </section>
  );
}
