import type { ReactNode } from 'react';

import { Countdown } from '../../components/Countdown';
import { NoDepartures, PredictionsWarning } from '../../components/ServiceNotices';
import type { Branch, Call, Journey, JourneysResponse, Ride } from '../../types/api';
import { busNumber, shortHeadsign } from '../../utils/live';
import { formatTime, lateness, minutesLate } from '../../utils/time';

interface Props {
  response: JourneysResponse;
  now: number;
  onSelectBus: (id: string) => void;
  onSelectStop: (id: string) => void;
}

export const expected = (call: Call) => call.estimatedTime ?? call.scheduledTime;

const lastRide = (journey: Journey) => journey.rides[1] ?? journey.rides[0];

/** The next journey step by step, then the ones after it. */
export function JourneyDetails({ response, now, onSelectBus, onSelectStop }: Props) {
  const { journeys, canceledDepartures, predictionsStatus } = response;
  const [next, ...later] = journeys;
  return (
    <>
      {canceledDepartures.map((time) => (
        <p key={time} className="warning">
          The {formatTime(time)} bus is cancelled.
        </p>
      ))}
      {next ? (
        <>
          <PredictionsWarning status={predictionsStatus} />
          <EarlyWarning board={next.rides[0].board} />
          <Timeline journey={next} onSelectBus={onSelectBus} onSelectStop={onSelectStop} />
        </>
      ) : (
        <NoDepartures {...response} noun="trips" />
      )}
      {later.length > 0 && (
        <>
          <h3>After that</h3>
          <ul className="rows">
            {later.map((journey) => (
              <LaterJourney key={journey.rides[0].tripId} journey={journey} now={now} />
            ))}
          </ul>
        </>
      )}
    </>
  );
}

function EarlyWarning({ board }: { board: Call }) {
  if (board.estimatedTime === null) return null;
  const early = -minutesLate(board.scheduledTime, board.estimatedTime);
  if (early < 1) return null;
  return <p className="warning">This bus is running {early} min early. Leave sooner.</p>;
}

interface TimelineProps {
  journey: Journey;
  onSelectBus: (id: string) => void;
  onSelectStop: (id: string) => void;
}

function Timeline({ journey, onSelectBus, onSelectStop }: TimelineProps) {
  const first = journey.rides[0];
  const last = lastRide(journey);
  return (
    <ol className="timeline">
      <Step branch={first.branch} time={expected(first.board)}>
        <StopButton action="Get on at" call={first.board} onSelect={onSelectStop} />
        <Timing call={first.board} />
        <RideLine ride={first} onSelectBus={onSelectBus} />
      </Step>
      {journey.transfer !== 'none' && <Meadowvale journey={journey} onSelectBus={onSelectBus} />}
      <Step time={expected(last.alight)}>
        <StopButton action="Get off at" call={last.alight} onSelect={onSelectStop} />
        <Timing call={last.alight} />
      </Step>
    </ol>
  );
}

interface StepProps {
  /** Colours the line down to the next step. The last step has none. */
  branch?: Branch;
  time: string;
  children: ReactNode;
}

function Step({ branch, time, children }: StepProps) {
  return (
    <li data-branch={branch}>
      <time dateTime={time}>{formatTime(time)}</time>
      <div className="step-text">{children}</div>
    </li>
  );
}

interface StopButtonProps {
  action: string;
  call: Call;
  onSelect: (id: string) => void;
}

function StopButton({ action, call, onSelect }: StopButtonProps) {
  return (
    <button
      type="button"
      className="link"
      onClick={() => {
        onSelect(call.stop.id);
      }}
    >
      {action} {call.stop.name}
    </button>
  );
}

function RideLine({ ride, onSelectBus }: { ride: Ride; onSelectBus: (id: string) => void }) {
  const { vehicle } = ride;
  return (
    <>
      <span className="headsign">{shortHeadsign(ride.headsign)}</span>
      {vehicle && (
        <button
          type="button"
          className="button"
          onClick={() => {
            onSelectBus(vehicle.id);
          }}
        >
          Show bus {busNumber(vehicle)}
        </button>
      )}
    </>
  );
}

function Meadowvale({
  journey,
  onSelectBus,
}: {
  journey: Extract<Journey, { rides: [Ride, Ride] }>;
  onSelectBus: (id: string) => void;
}) {
  const [first, second] = journey.rides;
  const arrives = expected(first.alight);
  const leaves = expected(second.board);
  const wait = Math.max(0, minutesLate(arrives, leaves));
  const stay = journey.transfer === 'stay_onboard';
  return (
    <Step branch={second.branch} time={arrives}>
      <strong className="transfer" data-stay={stay}>
        {stay ? 'Stay onboard at Meadowvale' : 'Change buses at Meadowvale'}
      </strong>
      <span>
        <span className="headsign" data-branch={first.branch}>
          {shortHeadsign(first.headsign)}
        </span>
        {stay ? ' becomes ' : ', then take '}
        <span className="headsign">{shortHeadsign(second.headsign)}</span>
      </span>
      <Timing call={first.alight} />
      <span>
        {wait === 0
          ? 'Leaves again right away'
          : `Leaves at ${formatTime(leaves)}, after ${wait} min`}
        {second.board.estimatedTime === null && ' (scheduled)'}
      </span>
      {!stay && second.vehicle && (
        <button
          type="button"
          className="button"
          onClick={() => {
            if (second.vehicle) onSelectBus(second.vehicle.id);
          }}
        >
          Show bus {busNumber(second.vehicle)}
        </button>
      )}
    </Step>
  );
}

/** Always says whether a time is an estimate, and what was scheduled. */
function Timing({ call }: { call: Call }) {
  if (call.estimatedTime === null) return <span>Scheduled, no live time</span>;
  const difference = lateness(call.scheduledTime, call.estimatedTime);
  const basis =
    call.estimateSource === 'position'
      ? "Estimated from the bus's position"
      : call.estimateSource === 'previous_trip'
        ? "Estimated from the bus's earlier trip"
        : 'Estimated';
  if (difference === null) return <span>{basis}, on time</span>;
  return (
    <span>
      {basis}, scheduled {formatTime(call.scheduledTime)},{' '}
      <span className="late">{difference}</span>
    </span>
  );
}

const transferNames = {
  none: 'One bus, no stop at Meadowvale',
  stay_onboard: 'Stay onboard at Meadowvale',
  change_buses: 'Change buses at Meadowvale',
};

function LaterJourney({ journey, now }: { journey: Journey; now: number }) {
  const { board, alight } = { ...journey.rides[0], alight: lastRide(journey).alight };
  const difference =
    board.estimatedTime === null ? null : lateness(board.scheduledTime, board.estimatedTime);
  return (
    <li className="row" data-branch={journey.rides[0].branch}>
      <Countdown expected={expected(board)} status={board.status} now={now} />
      <span className="row-text">
        <strong>
          {formatTime(expected(board))} to {formatTime(expected(alight))}
        </strong>
        <span>{transferNames[journey.transfer]}</span>
        <span>
          {board.estimatedTime === null
            ? 'Scheduled, no live time'
            : difference === null
              ? 'Estimated, on time'
              : `Estimated, scheduled ${formatTime(board.scheduledTime)}`}
        </span>
        {difference !== null && <span className="late">{difference}</span>}
      </span>
    </li>
  );
}
