import { cleanup, render } from '@testing-library/react';
import { afterEach, expect, it } from 'vitest';

import { NOON, departure, departures } from '../../test/fixtures';
import type { Departure, DeparturesResponse } from '../../types/api';
import { DepartureList } from './DepartureList';

afterEach(cleanup);

const text = (response: DeparturesResponse) =>
  render(<DepartureList response={response} now={NOON} />).container.textContent;

const one = (changes: Partial<Departure>) => text(departures({ departures: [departure(changes)] }));

it('says when only the schedule is known', () => {
  const shown = one({});
  expect(shown).toContain('10 min');
  expect(shown).toContain('Scheduled 12:10 p.m., no live time');
});

it('shows a late bus with both times and a difference that adds up', () => {
  const shown = one({
    status: 'predicted',
    predictedDeparture: '2026-12-24T12:12:50-05:00',
    vehicle: { id: '4458', label: '2458', freshness: 'live' },
  });
  expect(shown).toContain('12 min');
  expect(shown).toContain('Estimated 12:12 p.m., scheduled 12:10 p.m.');
  expect(shown).toContain('2 min late');
  expect(shown).toContain('Bus 2458');
});

it('warns about an early bus', () => {
  const shown = one({ status: 'predicted', predictedDeparture: '2026-12-24T12:07:00-05:00' });
  expect(shown).toContain('3 min early');
});

it('shows due, cancelled and distant departures without a misleading countdown', () => {
  expect(one({ status: 'due', predictedDeparture: '2026-12-24T11:59:40-05:00' })).toContain('Due');
  expect(one({ status: 'canceled' })).toContain('Cancelled');
  expect(one({ scheduledDeparture: '2026-12-24T14:28:00-05:00' })).toContain('2:28 p.m.');
});

it('warns when predictions are missing', () => {
  expect(text(departures({ predictionsStatus: 'unavailable' }))).toContain(
    'These are scheduled times',
  );
});

it.each([
  ['ended', 'No more departures today'],
  ['no_service', 'No service from this stop today'],
  ['unknown', "Today's schedule has not been published"],
] as const)('explains an empty list when service is %s', (serviceStatus, message) => {
  const shown = text(departures({ serviceStatus, departures: [] }));
  expect(shown).toContain(message);
  expect(shown).toContain('Monday, December 28');
});
