import { useCallback, useMemo, useState } from 'react';

import { BranchFilter } from './components/BranchFilter';
import { Header } from './components/Header';
import { Loading } from './components/Loading';
import { Notice } from './components/Notice';
import { StopSelect } from './components/StopSelect';
import { BusDetails } from './features/buses/BusDetails';
import { BusList } from './features/buses/BusList';
import { Departures } from './features/stops/Departures';
import { StopDetails } from './features/stops/StopDetails';
import { PlacesForm } from './features/journeys/PlacesForm';
import { Trips } from './features/journeys/Trips';
import { useNow } from './hooks/useNow';
import { usePolling } from './hooks/usePolling';
import { useSavedPlaces } from './hooks/useSavedPlaces';
import { RouteMap, type SavedStops } from './map/RouteMap';
import { fetchRoute, fetchTrip, fetchVehicles } from './services/api';
import type { TripResponse } from './types/api';
import type { BranchChoice, Selection } from './types/ui';
import { canInstallOnApple } from './utils/install';
import { agedVehicles } from './utils/live';

const REFRESH_MS = 15_000;
/** The City asks everyone who passes on its data to pass on these terms too. */
const DATA_TERMS_URL = 'https://www.mississauga.ca/file/COM/CityOfMississaugaTermsOfUse.pdf';

export function App() {
  const now = useNow();
  const route = usePolling(fetchRoute, null);
  const live = usePolling(fetchVehicles, REFRESH_MS);
  const [branch, setBranch] = useState<BranchChoice>('all');
  const [selection, setSelection] = useState<Selection | null>(null);
  const { places, update: updatePlaces } = useSavedPlaces();
  const [editingPlaces, setEditingPlaces] = useState(false);
  const hasTrips = places.home.length > 0 && places.gym.length > 0;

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
  const trip = useTrip(bus?.tripId ?? null);

  const savedStops: SavedStops = useMemo(() => {
    const labels = new Map<string, string | null>(places.favourites.map((id) => [id, null]));
    for (const [name, ids] of [
      ['Home', places.home],
      ['Gym', places.gym],
    ] as const) {
      ids.forEach((id, index) => labels.set(id, index === 0 ? name : null));
    }
    return labels;
  }, [places]);
  const favourites = route.data?.stops.filter((item) => places.favourites.includes(item.id)) ?? [];
  const toggleFavourite = (id: string) => {
    const others = places.favourites.filter((item) => item !== id);
    const removing = others.length < places.favourites.length;
    updatePlaces({ ...places, favourites: removing ? others : [...others, id] });
  };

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
          highlightedShapeId={trip?.shapeId ?? null}
          savedStops={savedStops}
          onSelect={setSelection}
        />
        <BranchFilter value={branch} onChange={setBranch} />
      </div>
      <main className="panel">
        {selection?.kind === 'bus' &&
          (bus ? (
            <BusDetails key={bus.id} vehicle={bus} trip={trip} onClose={close} />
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
        {stop && (
          <StopDetails
            key={stop.id}
            stop={stop}
            now={now}
            isFavourite={places.favourites.includes(stop.id)}
            onToggleFavourite={() => {
              toggleFavourite(stop.id);
            }}
            onClose={close}
          />
        )}
        {!selection && editingPlaces && route.data && (
          <PlacesForm
            stops={route.data.stops}
            places={places}
            onSave={updatePlaces}
            onClose={() => {
              setEditingPlaces(false);
            }}
          />
        )}
        {!selection && !editingPlaces && (
          <>
            {renderTrips()}
            {favourites.length > 0 && (
              <section>
                <h2>Favourite stops</h2>
                <ul className="rows">
                  {favourites.map((item) => (
                    <li key={item.id}>
                      <button
                        type="button"
                        className="favourite"
                        onClick={() => {
                          selectStop(item.id);
                        }}
                      >
                        {item.name}
                      </button>
                    </li>
                  ))}
                </ul>
              </section>
            )}
            <section>
              <h2>Buses on the road</h2>
              {renderBuses()}
            </section>
            <section>
              <h2>Leaving Meadowvale</h2>
              {renderMeadowvale()}
            </section>
            {route.data && (
              <StopSelect
                label="Find a stop"
                stops={route.data.stops}
                value=""
                onChange={selectStop}
              />
            )}
            <footer>
              <p>Unofficial. Bus data from MiWay, checked every 15 seconds. Times are estimates.</p>
              <a href={DATA_TERMS_URL} target="_blank" rel="noreferrer">
                Terms of use for the City of Mississauga&apos;s data
              </a>
            </footer>
          </>
        )}
      </main>
    </div>
  );

  function renderTrips() {
    const edit = () => {
      setEditingPlaces(true);
    };
    if (hasTrips) {
      return (
        <Trips
          key={[...places.home, 'to', ...places.gym].join()}
          places={places}
          now={now}
          onEdit={edit}
          onSelectBus={selectBus}
          onSelectStop={selectStop}
        />
      );
    }
    // The stops to choose from come with the route.
    if (!route.data) return null;
    return (
      <section>
        <h2>When to leave</h2>
        <p className="hint">
          Choose your home and gym stops to see your next bus, and whether you can stay onboard at
          Meadowvale. They are saved only on this device.
        </p>
        {canInstallOnApple() && (
          <p className="hint">
            Want this on your Home Screen? Do that first: open the Share menu and choose Add to Home
            Screen. The installed app can&apos;t see stops saved here.
          </p>
        )}
        <button type="button" className="button primary" onClick={edit}>
          Choose stops
        </button>
      </section>
    );
  }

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

/** Tells which line a bus follows and what it does next. */
function useTrip(tripId: string | null): TripResponse | null {
  const load = useCallback(
    async (signal: AbortSignal) => (tripId === null ? null : fetchTrip(tripId, signal)),
    [tripId],
  );
  const { data } = usePolling(load, null);
  // Ignore the previous trip's answer while the next one loads.
  return data?.id === tripId ? data : null;
}
