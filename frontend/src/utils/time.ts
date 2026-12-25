// Always Toronto time: a traveller's phone may be set to another zone.
const ZONE = 'America/Toronto';
const clock = new Intl.DateTimeFormat('en-CA', {
  timeZone: ZONE,
  hour: 'numeric',
  minute: '2-digit',
});
const clockWithSeconds = new Intl.DateTimeFormat('en-CA', {
  timeZone: ZONE,
  hour: 'numeric',
  minute: '2-digit',
  second: '2-digit',
});
const longDate = new Intl.DateTimeFormat('en-CA', {
  timeZone: 'UTC',
  weekday: 'long',
  month: 'long',
  day: 'numeric',
});

export const formatTime = (time: string | number) => clock.format(new Date(time));
export const formatTimeWithSeconds = (time: number) => clockWithSeconds.format(new Date(time));

/** Formats a plain date such as 2026-12-28, which has no time zone. */
export const formatDate = (date: string) => longDate.format(new Date(`${date}T00:00:00Z`));

/** Whole minutes left, rounded down so that nobody is told they have longer. */
export const minutesUntil = (time: string, now: number) =>
  Math.floor((Date.parse(time) - now) / 60_000);

/** Compares the minutes as shown, so a difference always adds up on screen. */
export function minutesLate(scheduled: string, estimated: string): number {
  const minute = (time: string) => Math.floor(Date.parse(time) / 60_000);
  return minute(estimated) - minute(scheduled);
}

/** "3 min late", "2 min early", or nothing when on time. */
export function lateness(scheduled: string, estimated: string): string | null {
  const minutes = minutesLate(scheduled, estimated);
  if (minutes === 0) return null;
  return minutes > 0 ? `${minutes} min late` : `${-minutes} min early`;
}

export function formatAge(seconds: number): string {
  if (seconds < 60) return `${Math.max(0, Math.floor(seconds))} sec ago`;
  return `${Math.floor(seconds / 60)} min ago`;
}
