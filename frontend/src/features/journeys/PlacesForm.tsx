import { type SubmitEvent, useState } from 'react';

import { PanelHeading } from '../../components/PanelHeading';
import { StopSelect } from '../../components/StopSelect';
import type { SavedPlaces } from '../../services/savedPlaces';
import type { RouteStop } from '../../types/api';
import { stopsBeside } from '../../utils/places';

interface Props {
  stops: RouteStop[];
  places: SavedPlaces;
  /** Returns whether the browser accepted the places. */
  onSave: (places: SavedPlaces) => boolean;
  onClose: () => void;
}

export function PlacesForm({ stops, places, onSave, onClose }: Props) {
  const [home, setHome] = useState(places.home);
  const [gym, setGym] = useState(places.gym);
  const [problem, setProblem] = useState<string | null>(null);

  const save = (next: SavedPlaces) => {
    if (onSave(next)) onClose();
    else setProblem("This browser didn't save your stops. Check that it isn't in private mode.");
  };
  const submit = (event: SubmitEvent) => {
    event.preventDefault();
    if (home.length === 0 || gym.length === 0) setProblem('Choose a stop for both places.');
    else if (home.some((id) => gym.includes(id))) setProblem('Home and gym need different stops.');
    else save({ ...places, home, gym });
  };

  return (
    <section>
      <PanelHeading
        title="Your stops"
        subtitle="Saved only on this device, not in an account."
        onClose={onClose}
      />
      <form onSubmit={submit}>
        <PlaceField label="Home" stops={stops} value={home} onChange={setHome} />
        <PlaceField label="Gym" stops={stops} value={gym} onChange={setGym} />
        {problem !== null && (
          <p className="warning" role="alert">
            {problem}
          </p>
        )}
        <div className="actions">
          <button type="submit" className="button primary">
            Save stops
          </button>
          {places.home.length + places.gym.length > 0 && (
            <button
              type="button"
              className="button"
              onClick={() => {
                save({ ...places, home: [], gym: [] });
              }}
            >
              Remove both
            </button>
          )}
        </div>
      </form>
    </section>
  );
}

interface FieldProps {
  label: string;
  stops: RouteStop[];
  /** The chosen stop first, then any beside it. */
  value: string[];
  onChange: (ids: string[]) => void;
}

function PlaceField({ label, stops, value, onChange }: FieldProps) {
  const main = stops.find((stop) => stop.id === value[0]);
  const beside = main ? stopsBeside(main, stops) : [];
  return (
    <fieldset>
      <legend className="visually-hidden">{label}</legend>
      <StopSelect
        label={`${label} stop`}
        stops={stops}
        value={main?.id ?? ''}
        onChange={(id) => {
          const chosen = stops.find((stop) => stop.id === id);
          if (chosen) onChange([id, ...stopsBeside(chosen, stops).map((stop) => stop.id)]);
        }}
      />
      {beside.length > 0 && (
        <p className="hint">Buses can use the other side of the street at some times of day.</p>
      )}
      {beside.map((stop) => (
        <label key={stop.id} className="check">
          <input
            type="checkbox"
            checked={value.includes(stop.id)}
            onChange={(event) => {
              onChange(
                event.target.checked ? [...value, stop.id] : value.filter((id) => id !== stop.id),
              );
            }}
          />
          <span>
            Also use {stop.name} ({stop.id})
          </span>
        </label>
      ))}
    </fieldset>
  );
}
