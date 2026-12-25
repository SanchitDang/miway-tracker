import { beforeEach, expect, it, vi } from 'vitest';

import { NO_PLACES, loadPlaces, savePlaces } from './savedPlaces';

const places = { home: ['4531'], gym: ['2208', '2281'], favourites: ['2244'] };

beforeEach(() => {
  localStorage.clear();
});

it('remembers places', () => {
  expect(loadPlaces()).toEqual(NO_PLACES);
  expect(savePlaces(places)).toBe(true);
  expect(loadPlaces()).toEqual(places);
});

it.each(['not json', '"text"', '{"home":"4531"}', '{"home":[5,null]}'])(
  'starts again when it finds %s',
  (saved) => {
    localStorage.setItem('route90.places', saved);
    expect(loadPlaces()).toEqual(NO_PLACES);
  },
);

it('says so when the browser refuses to store them', () => {
  vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
    throw new DOMException('Full', 'QuotaExceededError');
  });
  expect(savePlaces(places)).toBe(false);
});
