import type { Branch, RouteStop } from '../types/api';
import { branchNames } from '../utils/live';

interface Props {
  label: string;
  stops: RouteStop[];
  /** Empty while nothing is chosen. */
  value: string;
  onChange: (id: string) => void;
}

const groups: Branch[] = ['terragar', 'copenhagen', 'other'];

/** Reaches every stop without the map, by keyboard, screen reader or thumb. */
export function StopSelect({ label, stops, value, onChange }: Props) {
  const sorted = [...stops].sort((a, b) => a.name.localeCompare(b.name));
  return (
    <label className="stop-select">
      {label}
      <select
        value={value}
        onChange={(event) => {
          onChange(event.target.value);
        }}
      >
        <option value="" disabled>
          Choose a stop
        </option>
        {groups.map((branch) => {
          const inGroup = sorted.filter((stop) => stop.branches.includes(branch));
          if (inGroup.length === 0) return null;
          return (
            <optgroup key={branch} label={branchNames[branch]}>
              {inGroup.map((stop) => (
                <option key={stop.id} value={stop.id}>
                  {stop.name} ({stop.id})
                </option>
              ))}
            </optgroup>
          );
        })}
      </select>
    </label>
  );
}
