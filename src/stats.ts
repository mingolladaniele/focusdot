/** Tile primary value for focus minutes today */
export function statFocusTodayValue(minutes: number): string {
  if (minutes < 60) return `${minutes}m`;
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return `${h}h ${m}m`;
}

/** Streak in days, e.g. "4d" ("0d" when there is none) */
export function statStreakValue(days: number): string {
  return `${days}d`;
}

/** Focus minutes over a period (week, month, year); minutes are dropped from 10h up */
export function statPeriodMinutesValue(minutes: number): string {
  const hours = Math.floor(minutes / 60);
  if (hours >= 10) return `${hours}h`;
  const remainingMinutes = minutes % 60;
  return `${hours}h ${remainingMinutes}m`;
}

/** @deprecated alias — use statPeriodMinutesValue */
export function statWeekValue(minutes: number): string {
  return statPeriodMinutesValue(minutes);
}
