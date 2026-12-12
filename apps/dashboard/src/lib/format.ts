const clock = new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit" });
const day = new Intl.DateTimeFormat("en-GB", { weekday: "short", day: "numeric", month: "short" });

export const formatCents = (cents: number) =>
  (cents / 100).toLocaleString("en", { minimumFractionDigits: 2, maximumFractionDigits: 2 });

export const formatClock = (date: Date) => clock.format(date);

export const formatDay = (date: Date) => day.format(date);

/** To the minute: "under a minute", "45 min", "2 h", "2 h 5 min". */
export function formatDuration(ms: number): string {
  const minutes = Math.round(ms / 60_000);
  if (minutes < 1) return "under a minute";
  const [hours, rest] = [Math.floor(minutes / 60), minutes % 60];
  return [hours > 0 && `${hours} h`, rest > 0 && `${rest} min`].filter(Boolean).join(" ");
}

const percent = new Intl.NumberFormat("en", { style: "percent", maximumFractionDigits: 0 });

export const formatPercent = (share: number) => percent.format(share);

export const formatCount = (count: number) => count.toLocaleString("en", { maximumFractionDigits: 1 });
