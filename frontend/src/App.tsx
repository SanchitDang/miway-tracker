import { useCallback, useMemo, useState } from 'react';

import { BranchFilter } from './components/BranchFilter';
import { Header } from './components/Header';
import { Loading } from './components/Loading';
import { Notice } from './components/Notice';
import { BusDetails } from './features/buses/BusDetails';
import { BusList } from './features/buses/BusList';
import { Departures } from './features/stops/Departures';
import { StopDetails } from './features/stops/StopDetails';
import { StopPicker } from './features/stops/StopPicker';
import { useNow } from './hooks/useNow';
import { usePolling } from './hooks/usePolling';
import { RouteMap } from './map/RouteMap';
import { fetchRoute, fetchTrip, fetchVehicles } from './services/api';
import type { BranchChoice, Selection } from './types/ui';
import { agedVehicles } from './utils/live';

const REFRESH_MS = 15_000;

export function App() {
  const now = useNow();
  const route = usePolling(fetchRoute, null);
  const live = usePolling(fetchVehicles, REFRESH_MS);
  const [branch, setBranch] = useState<BranchChoice>('all');
  const [selection, setSelection] = useState<Selection | null>(null);

  const selectBus = useCallback((id: string) => {
    setSelection({ kind: 'bus', id });
  }, []);
  const selectStop = useCallback((id: string) => {
    setSelection({ kind: 'stop', id });
  }, []);
  const close = () => {
    setSelection(null);
  };

  // Ages change every second, but the map only needs a change every ten.
  const mapTime = Math.floor(now / 10_000) * 10_000;
  const visibleAt = useCallback(
    (time: number) =>
      live.data && live.receivedAt !== null
        ? agedVehicles(live.data, live.receivedAt, time).filter(
            (vehicle) => branch === 'all' || vehicle.branch === branch,
          )
        : [],
    [live.data, live.receivedAt, branch],
  );
  const mapVehicles = useMemo(() => visibleAt(mapTime), [visibleAt, mapTime]);
  const vehicles = visibleAt(now);

  const bus = selection?.kind === 'bus' ? vehicles.find((item) => item.id === selection.id) : null;
  const stop =
    selection?.kind === 'stop'
      ? route.data?.stops.find((item) => item.id === selection.id)
      : undefined;
  const shapeId = useTripShape(bus?.tripId ?? null);

  return (
    <div className="app">
      <Header
        live={live}
        onRefresh={() => {
          live.refresh();
          if (!route.data) route.refresh();
        }}
      />
      <div className="map-area">
        <RouteMap
          route={route.data}
          vehicles={mapVehicles}
          branch={branch}
          selection={selection}
          highlightedShapeId={shapeId}
          onSelect={setSelection}
        />
        <BranchFilter value={branch} onChange={setBranch} />
      </div>
      <main className="panel">
        {selection?.kind === 'bus' &&
          (bus ? (
            <BusDetails key={bus.id} vehicle={bus} onClose={close} />
          ) : (
            <>
              <Notice title="This bus is no longer reporting">
                It may have finished its trip, or it is on the branch you have hidden.
              </Notice>
              <button type="button" className="button" onClick={close}>
                Back to all buses
              </button>
            </>
          ))}
        {stop && <StopDetails key={stop.id} stop={stop} now={now} onClose={close} />}
        {!selection && (
          <>
            <section>
              <h2>Buses on the road</h2>
              {renderBuses()}
            </section>
            <section>
              <h2>Leaving Meadowvale</h2>
              {renderMeadowvale()}
            </section>
            {route.data && <StopPicker stops={route.data.stops} onSelect={selectStop} />}
            <footer>
              Unofficial. Bus data from MiWay, checked every 15 seconds. Times are estimates.
            </footer>
          </>
        )}
      </main>
    </div>
  );

  function renderBuses() {
    if (vehicles.length > 0) return <BusList vehicles={vehicles} onSelect={selectBus} />;
    if (live.error) {
      return (
        <Notice title="Live buses didn't load" onRetry={live.refresh}>
          {live.error.message}
        </Notice>
      );
    }
    if (!live.data) return <Loading title="Looking for buses" />;
    return (
      <Notice title="No buses are reporting right now">
        {branch === 'all'
          ? 'Check the scheduled times below.'
          : 'Choose Both to include the other branch.'}
      </Notice>
    );
  }

  function renderMeadowvale() {
    const terminal = route.data?.terminalStopId;
    if (terminal) return <Departures key={terminal} stopId={terminal} limit={4} now={now} />;
    if (route.error) {
      return (
        <Notice title="The route didn't load" onRetry={route.refresh}>
          {route.error.message}
        </Notice>
      );
    }
    return <Loading title="Loading departures" />;
  }
}

/** Finds which route line a trip follows, as Copenhagen's changes in the day. */
function useTripShape(tripId: string | null): string | null {
  const load = useCallback(
    async (signal: AbortSignal) =>
      tripId === null ? null : { tripId, shapeId: (await fetchTrip(tripId, signal)).shapeId },
    [tripId],
  );
  const { data } = usePolling(load, null);
  // Ignore the previous trip's answer while the next one loads.
  return data?.tripId === tripId ? data.shapeId : null;
}
