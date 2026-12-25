import { cleanup, render } from '@testing-library/react';
import { afterEach, expect, it } from 'vitest';

import { NOON, call, gymRide, homeRide, journeys } from '../../test/fixtures';
import type { JourneysResponse } from '../../types/api';
import { JourneyDetails } from './JourneyDetails';

afterEach(cleanup);

const nothing = () => undefined;
const text = (changes: Partial<JourneysResponse> = {}) =>
  render(
    <JourneyDetails
      response={journeys(changes)}
      now={NOON}
      onSelectBus={nothing}
      onSelectStop={nothing}
    />,
  ).container.textContent;

const board = (estimated: string) =>
  call('4531', 'Rosehurst Dr', '12:18', {
    estimatedTime: `2026-12-24T${estimated}-05:00`,
    estimateSource: 'miway',
    status: 'predicted',
  });

it('explains a journey on one bus through Meadowvale', () => {
  const shown = text();
  expect(shown).toContain('12:18 p.m.Get on at Rosehurst Dr');
  expect(shown).toContain('Stay onboard at Meadowvale');
  expect(shown).toContain('90W Terragar becomes 90E Copenhagen');
  expect(shown).toContain('Leaves at 12:35 p.m., after 5 min (scheduled)');
  expect(shown).toContain('12:44 p.m.Get off at Canberra Rd');
  expect(shown).toContain('Scheduled, no live time');
});

it('never says to stay onboard when the bus changes', () => {
  const shown = text({
    journeys: [{ transfer: 'change_buses', rides: [homeRide(), gymRide()] }],
  });
  expect(shown).toContain('Change buses at Meadowvale');
  expect(shown).toContain('90W Terragar, then take 90E Copenhagen');
  expect(shown).not.toContain('Stay onboard');
});

it('shows one ride without a stop at Meadowvale', () => {
  const shown = text({ journeys: [{ transfer: 'none', rides: [homeRide()] }] });
  expect(shown).toContain('Get off at Drop Off');
  expect(shown).not.toContain('at Meadowvale');
});

it('labels estimates and keeps the scheduled time beside them', () => {
  const late = text({
    journeys: [
      { transfer: 'stay_onboard', rides: [homeRide({ board: board('12:21:40') }), gymRide()] },
    ],
  });
  expect(late).toContain('12:21 p.m.Get on');
  expect(late).toContain('Estimated, scheduled 12:18 p.m., 3 min late');
  expect(late).not.toContain('Leave sooner');
});

it('warns about an early bus', () => {
  const early = text({
    journeys: [
      { transfer: 'stay_onboard', rides: [homeRide({ board: board('12:16:10') }), gymRide()] },
    ],
  });
  expect(early).toContain('This bus is running 2 min early. Leave sooner.');
});

it('lists later journeys and cancelled buses', () => {
  const later = homeRide({ tripId: 't5', board: call('4531', 'Rosehurst Dr', '12:48') });
  const shown = text({
    journeys: [
      { transfer: 'stay_onboard', rides: [homeRide(), gymRide()] },
      { transfer: 'change_buses', rides: [later, gymRide()] },
    ],
    canceledDepartures: ['2026-12-24T12:05:00-05:00'],
  });
  expect(shown).toContain('The 12:05 p.m. bus is cancelled.');
  expect(shown).toContain('After that48 min12:48 p.m. to 12:44 p.m.Change buses');
});

it('says when buses run again', () => {
  const shown = text({ journeys: [], serviceStatus: 'no_service' });
  expect(shown).toContain('No service from this stop today');
  expect(shown).toContain('The next trips are on Monday, December 28');
});
