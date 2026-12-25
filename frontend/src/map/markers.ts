import L from 'leaflet';

import type { Branch, Vehicle } from '../types/api';
import { branchNames, busNumber, motionText } from '../utils/live';

export const branchColors: Record<Branch, string> = {
  terragar: '#087f5b',
  copenhagen: '#2563eb',
  other: '#52606d',
};

/** Built from elements, not an HTML string, so feed text can't inject markup. */
export function busIcon(vehicle: Vehicle, selected: boolean): L.DivIcon {
  const badge = document.createElement('div');
  badge.className = 'bus-marker';
  badge.dataset.branch = vehicle.branch;
  badge.dataset.freshness = vehicle.freshness;
  badge.dataset.selected = String(selected);

  if (vehicle.freshness === 'live' && vehicle.motion !== 'stopped' && vehicle.bearing !== null) {
    const arrow = document.createElement('span');
    arrow.className = 'bus-marker-arrow';
    arrow.style.rotate = `${vehicle.bearing}deg`;
    badge.append(arrow);
  } else if (vehicle.motion === 'stopped') {
    const square = document.createElement('span');
    square.className = 'bus-marker-stopped';
    badge.append(square);
  }
  badge.append(busNumber(vehicle));

  return L.divIcon({ className: '', html: badge, iconSize: [72, 44], iconAnchor: [36, 22] });
}

export const busTitle = (vehicle: Vehicle) =>
  `Bus ${busNumber(vehicle)}, ${branchNames[vehicle.branch]}, ${motionText(vehicle)}`;
