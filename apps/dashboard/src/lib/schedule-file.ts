import type { Place } from "@evd/sdk";
import { formatClock } from "@/lib/format";
import { dayAfter, startOfDay } from "@/lib/history";
import type { Dates } from "@/lib/period";
import { problemWith, type NewAct } from "@/lib/schedule";

type Stage = Pick<Place, "id" | "name">;

const NAMES = {
  artist: ["artist", "name", "act", "performer", "band"],
  stage: ["stage", "place", "venue", "location"],
  day: ["day", "date"],
  start: ["start", "starts", "startsat", "starttime", "from", "begin", "begins"],
  end: ["end", "ends", "endsat", "endtime", "to", "until"],
} as const;

type Field = keyof typeof NAMES;

/** What a file says about one act, word for word. `heading` is the closest one above it that isn't a day or a stage. */
type Row = Partial<Record<Field | "heading", string>>;

const isBlock = (value: unknown): value is object => typeof value === "object" && value !== null;

const plain = (text: string) => text.normalize().toLowerCase().replace(/\s+/g, " ").trim();

function fieldOf(key: string): Field | undefined {
  const word = plain(key).replace(/[^a-z]/g, "");
  return (Object.keys(NAMES) as Field[]).find((field) => (NAMES[field] as readonly string[]).includes(word));
}

const DAY = /^(?:(\d{4})-(\d{1,2})-(\d{1,2})|(\d{1,2})[./-](\d{1,2})[./-](\d{4}))(?=$|[T\s,])[T\s,]*/i;
const CLOCK = /^(\d{1,2})(?:[:.](\d{2}))?(?::\d{2}(?:\.\d+)?)?\s*(am|pm)?$/i;
const OFFSET = /\s*(?:(Z)|([+-])(\d{2}):?(\d{2}))$/i;

function readDay(text: string): { day: Date; rest: string } | undefined {
  const [match, isoYear, isoMonth, isoDay, dayFirst, month, year] = DAY.exec(text.trim()) ?? [];
  if (match === undefined) return undefined;
  const [y, m, d] = [Number(isoYear ?? year), Number(isoMonth ?? month), Number(isoDay ?? dayFirst)];
  const day = new Date(y, m - 1, d);
  return day.getMonth() === m - 1 && day.getDate() === d ? { day, rest: text.trim().slice(match.length) } : undefined;
}

/** "20:00", "8pm" or "2026-12-12 20:00", which can end in a time zone such as "+02:00". Without a day, it's on `day`. */
function readMoment(text: string, day: Date | undefined): Date | undefined {
  const dated = readDay(text);
  const on = dated?.day ?? day;
  const time = dated?.rest ?? text.trim();
  const [zone, utc, sign, zoneHours, zoneMinutes] = (dated && OFFSET.exec(time)) ?? [""];
  const [match, hour, minute, half] = CLOCK.exec(time.slice(0, time.length - zone.length)) ?? [];
  if (!on || match === undefined) return undefined;
  const hours = half ? (Number(hour) % 12) + (half.toLowerCase() === "pm" ? 12 : 0) : Number(hour);
  const minutes = Number(minute ?? 0);
  if (hours > 24 || minutes > 59) return undefined;
  const [y, m, d] = [on.getFullYear(), on.getMonth(), on.getDate()];
  if (!utc && !sign) return new Date(y, m, d, hours, minutes);
  const ahead = sign ? (sign === "-" ? -1 : 1) * (Number(zoneHours) * 60 + Number(zoneMinutes)) : 0;
  return new Date(Date.UTC(y, m, d, hours, minutes - ahead));
}

/** A list of acts, or lists of them under their day or stage, however deep. */
function* rowsIn(value: unknown, above: Row, stages: ReadonlySet<string>): Generator<Row> {
  if (Array.isArray(value)) {
    for (const item of value) yield* rowsIn(item, above, stages);
    return;
  }
  if (!isBlock(value)) return;
  const row = { ...above };
  for (const [key, field] of Object.entries(value)) {
    const name = fieldOf(key);
    if (name && field !== null && !isBlock(field) && String(field).trim() !== "") row[name] = String(field).trim();
  }
  const blocks = Object.entries(value).filter(([, field]) => isBlock(field));
  if (blocks.length === 0 || (row.artist && row.start)) {
    yield row;
    return;
  }
  const under = (heading: string): Row => (readDay(heading) ? { day: heading } : stages.has(plain(heading)) ? { stage: heading } : { heading });
  const { artist: name, ...shared } = row;
  for (const [key, block] of blocks) yield* rowsIn(block, { ...shared, ...under(key), ...(name && under(name)) }, stages);
}

/** The cells of a CSV file, which Excel separates with semicolons or tabs in many countries. */
function readTable(text: string): string[][] {
  const [header = ""] = text.split(/\r?\n/, 1);
  const separator = [";", "\t", ","].reduce((best, next) => (header.split(next).length > header.split(best).length ? next : best));
  const lines: string[][] = [[""]];
  let isQuoted = false;
  for (let i = 0; i < text.length; i++) {
    const [char, line] = [text[i]!, lines.at(-1)!];
    if (isQuoted && char === '"' && text[i + 1] === '"') line[line.length - 1] += text[i++]!;
    else if (char === '"') isQuoted = !isQuoted;
    else if (!isQuoted && char === separator) line.push("");
    else if (!isQuoted && char === "\n") lines.push([""]);
    else if (isQuoted || char !== "\r") line[line.length - 1] += char;
  }
  return lines.filter((line) => line.some((cell) => cell.trim() !== ""));
}

/** Why nothing in a file can be read, for the organizer. */
class Unreadable extends Error {}

async function readText(file: File): Promise<string> {
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(await file.arrayBuffer());
  } catch {
    throw new Unreadable("This file isn't saved as UTF-8, so some letters can't be read. In Excel, save it as “CSV UTF-8”.");
  }
}

function parseTable(text: string): unknown {
  const [header = [], ...lines] = readTable(text);
  const missing = (["artist", "stage", "start", "end"] as const).filter((field) => !header.some((name) => fieldOf(name) === field));
  if (missing.length > 0) {
    throw new Unreadable(`The first line has to name the columns: artist, stage, day, start and end. There is no ${missing.join(", ")}.`);
  }
  return lines.map((line) => Object.fromEntries(header.map((name, i) => [name, line[i] ?? ""])));
}

async function parse(file: File): Promise<unknown> {
  const text = await readText(file);
  if (/\.(csv|tsv)$/i.test(file.name)) return parseTable(text);
  try {
    if (/^\s*[[{]/.test(text)) return JSON.parse(text);
    return (await import("yaml")).parse(text, { schema: "failsafe" });
  } catch {
    throw new Unreadable("This isn't a CSV, YAML or JSON file that can be read.");
  }
}

function toAct(row: Row, stages: Stage[], dates: Dates | undefined): NewAct | { problem: string } {
  if (!row.artist) return { problem: "has no artist." };
  const stageName = row.stage ?? row.heading;
  if (!stageName) return { problem: "has no stage." };
  const stage = stages.find(({ name }) => plain(name) === plain(stageName));
  if (!stage) return { problem: `is on “${stageName}”, which isn't a stage on the map. The stages are ${stages.map(({ name }) => `“${name}”`).join(", ")}.` };
  if (!row.start || !row.end) return { problem: row.start ? "has no end." : "has no start." };
  const onlyDay = dates && startOfDay(dates.from).getTime() === startOfDay(dates.to).getTime() ? startOfDay(dates.from) : undefined;
  const day = row.day === undefined ? onlyDay : readDay(row.day)?.day;
  if (row.day !== undefined && !day) return { problem: `has the day “${row.day}”. Write it like 2026-12-31.` };
  if (!day && !readDay(row.start)) return { problem: "has no day." };
  const from = readMoment(row.start, day);
  if (!from) return { problem: `starts at “${row.start}”. Write it like 20:30.` };
  const to = readMoment(row.end, startOfDay(from));
  if (!to) return { problem: `ends at “${row.end}”. Write it like 21:30.` };
  const isAfterMidnight = to <= from && !readDay(row.end);
  return { artist: row.artist, stageId: stage.id, from, to: isAfterMidnight ? readMoment(row.end, dayAfter(startOfDay(from)))! : to };
}

export interface ReadSchedule {
  acts: NewAct[];
  problems: string[];
}

export async function readSchedule(file: File, stages: Stage[], dates: Dates | undefined): Promise<ReadSchedule> {
  let content: unknown;
  try {
    content = await parse(file);
  } catch (error) {
    if (error instanceof Unreadable) return { acts: [], problems: [error.message] };
    throw error;
  }
  const acts: NewAct[] = [];
  const problems: string[] = [];
  for (const [i, row] of [...rowsIn(content, {}, new Set(stages.map(({ name }) => plain(name))))].entries()) {
    const act = toAct(row, stages, dates);
    const problem = "problem" in act ? act.problem : problemWith(act, acts, dates);
    if (problem) problems.push(`${row.artist ?? `Entry ${i + 1}`} ${problem}`);
    else if (!("problem" in act)) acts.push(act);
  }
  return { acts, problems: acts.length + problems.length > 0 ? problems : ["There are no artists in this file."] };
}

export const FORMATS = ["CSV", "YAML", "JSON"] as const;
export type Format = (typeof FORMATS)[number];

const isoDay = (day: Date) => [day.getFullYear(), day.getMonth() + 1, day.getDate()].map((part) => String(part).padStart(2, "0")).join("-");

/** The same that `readSchedule` takes. */
export async function writeSchedule(format: Format, acts: NewAct[], stages: Stage[]): Promise<string> {
  const rows = acts.map(({ artist, stageId, from, to }) => ({
    artist,
    stage: stages.find(({ id }) => id === stageId)?.name ?? "",
    day: isoDay(from),
    start: formatClock(from),
    end: formatClock(to),
  }));
  switch (format) {
    case "CSV": {
      const cell = (text: string) => (/[",;\n]/.test(text) ? `"${text.replaceAll('"', '""')}"` : text);
      return [["artist", "stage", "day", "start", "end"], ...rows.map(Object.values)].map((line) => `${line.map(cell).join(",")}\n`).join("");
    }
    case "YAML":
      return (await import("yaml")).stringify(rows);
    case "JSON":
      return `${JSON.stringify(rows, null, 2)}\n`;
  }
}
