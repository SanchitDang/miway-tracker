import L from 'leaflet';
import { useEffect, useRef } from 'react';

import type { RouteResponse, Vehicle } from '../types/api';
import type { BranchChoice, Selection } from '../types/ui';
import { branchColors, busIcon, busTitle } from './markers';

interface Props {
  route: RouteResponse | null;
  vehicles: Vehicle[];
  branch: BranchChoice;
  selection: Selection | null;
  /** The route line of the selected bus, drawn stronger than the others. */
  highlightedShapeId: string | null;
  onSelect: (selection: Selection) => void;
}

const MEADOWVALE: L.LatLngTuple = [43.5865, -79.7705];

/**
 * Leaflet manages its own elements outside React. Each effect below copies one
 * kind of data into the map.
 */
export function RouteMap(props: Props) {
  const { route, vehicles, branch, selection, highlightedShapeId, onSelect } = props;
  const container = useRef<HTMLDivElement>(null);
  const mapRef = useRef<L.Map | null>(null);
  const busMarkers = useRef(new Map<string, L.Marker>());
  const select = useRef(onSelect);

  useEffect(() => {
    select.current = onSelect;
  }, [onSelect]);

  useEffect(() => {
    if (!container.current) return;
    const markers = busMarkers.current;
    const map = L.map(container.current, {
      zoomControl: false,
      zoomSnap: 0.25,
      // Small stop dots still react to a finger that lands near them.
      renderer: L.canvas({ tolerance: 12 }),
    }).setView(MEADOWVALE, 14);
    L.control.zoom({ position: 'bottomright' }).addTo(map);
    L.tileLayer('https://tile.openstreetmap.org/{z}/{x}/{y}.png', {
      maxZoom: 19,
      attribution: '&copy; <a href="https://www.openstreetmap.org/copyright">OpenStreetMap</a>',
    }).addTo(map);
    mapRef.current = map;

    // The layout changes with the window, and Leaflet can't see that itself.
    const observer = new ResizeObserver(() => map.invalidateSize());
    observer.observe(container.current);
    return () => {
      observer.disconnect();
      markers.clear();
      map.remove();
      mapRef.current = null;
    };
  }, []);

  useEffect(() => {
    if (!mapRef.current || !route) return;
    const bounds = L.latLngBounds(route.shapes.flatMap((shape) => shape.points));
    if (bounds.isValid())
      mapRef.current.fitBounds(bounds, {
        // Leaves room for the branch filter above and the label below.
        paddingTopLeft: [16, 64],
        paddingBottomRight: [16, 48],
        animate: false,
      });
  }, [route]);

  const selectedStopId = selection?.kind === 'stop' ? selection.id : null;
  const selectedBusId = selection?.kind === 'bus' ? selection.id : null;

  useEffect(() => {
    const map = mapRef.current;
    if (!map || !route) return;
    const layer = L.layerGroup().addTo(map);

    // The highlighted line goes last, so it is drawn on top.
    const shapes = route.shapes
      .filter((shape) => branch === 'all' || shape.branch === branch)
      .sort((a, b) => Number(a.id === highlightedShapeId) - Number(b.id === highlightedShapeId));
    for (const shape of shapes) {
      const highlighted = shape.id === highlightedShapeId;
      L.polyline(shape.points, {
        color: branchColors[shape.branch],
        weight: highlighted ? 7 : 4,
        opacity: highlightedShapeId === null || highlighted ? 0.85 : 0.25,
        interactive: false,
      }).addTo(layer);
    }

    // Meadowvale and the selected stop go last: others lie almost on top of them.
    const rank = (id: string) => (id === selectedStopId ? 2 : id === route.terminalStopId ? 1 : 0);
    const stops = [...route.stops].sort((a, b) => rank(a.id) - rank(b.id));
    for (const stop of stops) {
      const isTerminal = stop.id === route.terminalStopId;
      const selected = stop.id === selectedStopId;
      if (branch !== 'all' && !stop.branches.includes(branch) && !selected) continue;
      const color = isTerminal ? '#102a43' : branchColors[stop.branches[0] ?? 'other'];
      const marker = L.circleMarker([stop.latitude, stop.longitude], {
        radius: selected ? 10 : isTerminal ? 9 : 5,
        color: selected ? '#102a43' : color,
        weight: selected ? 4 : 2,
        fillColor: isTerminal && !selected ? color : '#ffffff',
        fillOpacity: 1,
      });
      marker.on('click', () => {
        select.current({ kind: 'stop', id: stop.id });
      });
      if (isTerminal) {
        marker.bindTooltip('Meadowvale', {
          permanent: true,
          direction: 'bottom',
          offset: [0, 10],
          className: 'map-label',
        });
      }
      marker.addTo(layer);
    }
    return () => {
      layer.remove();
    };
  }, [route, branch, highlightedShapeId, selectedStopId]);

  useEffect(() => {
    const map = mapRef.current;
    if (!map) return;
    const markers = busMarkers.current;
    const shown = new Set(vehicles.map((vehicle) => vehicle.id));
    for (const [id, marker] of markers) {
      if (shown.has(id)) continue;
      marker.remove();
      markers.delete(id);
    }
    for (const vehicle of vehicles) {
      const position: L.LatLngTuple = [vehicle.latitude, vehicle.longitude];
      const icon = busIcon(vehicle, vehicle.id === selectedBusId);
      let marker = markers.get(vehicle.id);
      if (marker) {
        marker.setLatLng(position).setIcon(icon);
      } else {
        marker = L.marker(position, { icon, zIndexOffset: 1000 }).addTo(map);
        marker.on('click keypress', (event) => {
          const key = (event as L.LeafletKeyboardEvent).originalEvent.key as string | undefined;
          if (key && key !== 'Enter' && key !== ' ') return;
          select.current({ kind: 'bus', id: vehicle.id });
        });
        markers.set(vehicle.id, marker);
      }
      marker.getElement()?.setAttribute('aria-label', busTitle(vehicle));
    }
  }, [vehicles, selectedBusId]);

  // Move only when something new is chosen, never on a refresh: that would pull
  // the map away from someone who is exploring it.
  const latest = useRef({ route, vehicles });
  useEffect(() => {
    latest.current = { route, vehicles };
  }, [route, vehicles]);
  useEffect(() => {
    if (!selection || !mapRef.current) return;
    const places =
      selection.kind === 'bus' ? latest.current.vehicles : (latest.current.route?.stops ?? []);
    const place = places.find((item) => item.id === selection.id);
    if (place) mapRef.current.panTo([place.latitude, place.longitude]);
  }, [selection]);

  return <div ref={container} className="map" role="region" aria-label="Map of Route 90" />;
}
