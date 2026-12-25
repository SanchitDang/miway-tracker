import { MapLinks } from '../../components/MapLinks';
import { PanelHeading } from '../../components/PanelHeading';
import type { RouteStop } from '../../types/api';
import { branchNames } from '../../utils/live';
import { Departures } from './Departures';

interface Props {
  stop: RouteStop;
  now: number;
  isFavourite: boolean;
  onToggleFavourite: () => void;
  onClose: () => void;
}

export function StopDetails(props: Props) {
  const { stop, now, isFavourite, onToggleFavourite, onClose } = props;
  const branches = stop.branches.map((branch) => branchNames[branch]).join(' and ');
  return (
    <section>
      <PanelHeading
        title={stop.name}
        subtitle={`Stop ${stop.id}, ${branches} branch${stop.branches.length > 1 ? 'es' : ''}`}
        onClose={onClose}
      />
      <Departures stopId={stop.id} limit={6} now={now} />
      <div className="actions">
        <button
          type="button"
          className="button"
          aria-pressed={isFavourite}
          onClick={onToggleFavourite}
        >
          {isFavourite ? 'Remove from favourites' : 'Add to favourites'}
        </button>
      </div>
      <MapLinks place={stop} />
    </section>
  );
}
