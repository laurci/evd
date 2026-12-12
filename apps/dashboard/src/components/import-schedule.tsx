import { useState } from "react";
import { Download } from "lucide-react";
import type { Place } from "@evd/sdk";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { FileButton } from "@/components/ui/file-button";
import { useFestivals } from "@/lib/festivals";
import { atClock, datesOf } from "@/lib/period";
import { calendarDays, festivalDays, replaceSchedule, type Act, type NewAct } from "@/lib/schedule";
import { FORMATS, readSchedule, writeSchedule, type Format, type ReadSchedule } from "@/lib/schedule-file";

const EXAMPLE = `artist,stage,day,start,end
Irina Rimes,Main stage,2026-12-31,20:00,21:30
Khidja,Forest stage,2026-12-31,23:30,01:00`;

const count = (n: number, thing: string) => `${n} ${thing}${n === 1 ? "" : "s"}`;

function download(name: string, text: string) {
  const url = URL.createObjectURL(new Blob([text]));
  Object.assign(document.createElement("a"), { href: url, download: name }).click();
  URL.revokeObjectURL(url);
}

/** Something to start from, with the event's own stages and first day. */
function exampleActs(stages: Place[], day: Date): NewAct[] {
  return stages.map(({ id }, i) => ({ artist: `Artist ${i + 1}`, stageId: id, from: atClock(day, "20:00"), to: atClock(day, "21:30") }));
}

function Found({ acts, before }: { acts: NewAct[]; before: Act[] }) {
  const names = new Set(acts.map(({ artist }) => artist.toLowerCase()));
  const gone = before.filter(({ artist }) => !names.has(artist.toLowerCase()));
  const stages = new Set(acts.map(({ stageId }) => stageId)).size;
  const days = festivalDays(undefined, acts.map((act) => ({ ...act, id: 0, interested: 0 }))).length;
  return (
    <div className="flex flex-col gap-1 rounded-md border p-3">
      <p className="font-medium">
        {count(acts.length, "artist")} on {count(stages, "stage")} over {count(days, "day")}
      </p>
      {before.length > 0 && (
        <p className="text-muted-foreground">
          This replaces the current schedule.{" "}
          {gone.length > 0
            ? `No longer on it: ${gone.map(({ artist }) => artist).join(", ")}.`
            : "Everyone who is on it now stays, and people keep their reminders."}
        </p>
      )}
    </div>
  );
}

/** Reads a file, shows what's in it or everything that's wrong with it, then replaces the schedule. Open for as long as it is rendered. */
export function ImportSchedule({ acts, stages, onClose }: { acts: Act[]; stages: Place[]; onClose: () => void }) {
  const { current } = useFestivals();
  const dates = datesOf(current.period);
  const [file, setFile] = useState<{ name: string; read: ReadSchedule }>();
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);

  async function pick(file: File) {
    setFailed(false);
    setFile({ name: file.name, read: await readSchedule(file, stages, dates) });
  }

  async function save(acts: NewAct[], close: () => void) {
    setFailed(false);
    setBusy(true);
    try {
      await replaceSchedule(current.id, acts);
      close();
    } catch {
      setFailed(true);
      setBusy(false);
    }
  }

  async function write(format: Format) {
    const rows = acts.length > 0 ? acts : exampleActs(stages, dates ? calendarDays(dates)[0]! : new Date());
    download(`schedule.${format.toLowerCase()}`, await writeSchedule(format, rows, stages));
  }

  const isGood = file && file.read.problems.length === 0;

  return (
    <Dialog
      title="Import a schedule"
      description="A CSV file, which Excel and Google Sheets can save, with a line for everyone who plays. YAML and JSON work too."
      className="w-[34rem]"
      onClose={onClose}
    >
      {(close) => (
        <div
          className="flex flex-col gap-4 text-sm"
          onDragOver={(e) => e.preventDefault()}
          onDrop={(e) => {
            e.preventDefault();
            const dropped = e.dataTransfer.files[0];
            if (dropped) void pick(dropped);
          }}
        >
          {!file && <pre className="overflow-x-auto rounded-md border bg-background p-3 font-mono text-xs leading-5 text-muted-foreground">{EXAMPLE}</pre>}
          {file && (
            <p className="wrap-anywhere text-muted-foreground">
              From <strong className="font-medium text-foreground">{file.name}</strong>
            </p>
          )}
          {isGood && <Found acts={file.read.acts} before={acts} />}
          {file && !isGood && (
            <div role="alert" className="flex flex-col gap-2 rounded-md border border-destructive/50 p-3">
              <p className="font-medium">
                {file.read.acts.length > 0 ? `${count(file.read.problems.length, "problem")} to fix in the file first` : "This file can't be used"}
              </p>
              <ul className="flex max-h-60 list-disc flex-col gap-1 overflow-y-auto pl-4 wrap-anywhere text-muted-foreground">
                {file.read.problems.map((problem, i) => (
                  <li key={i}>{problem}</li>
                ))}
              </ul>
            </div>
          )}
          {failed && (
            <p role="alert" className="text-destructive">
              Couldn't save the schedule. Check your connection and try again.
            </p>
          )}
          <div className="flex items-center gap-2">
            {isGood && (
              <Button disabled={busy} onClick={() => void save(file.read.acts, close)}>
                {busy ? "Saving…" : acts.length > 0 ? "Replace schedule" : "Use this schedule"}
              </Button>
            )}
            <FileButton label={file ? "Pick another file" : "Pick a file"} accept=".csv,.tsv,.yaml,.yml,.json,.txt" variant={isGood ? "outline" : "default"} onPick={(file) => void pick(file)} />
            <Button variant="ghost" onClick={close}>
              Cancel
            </Button>
          </div>
          <div className="-mb-1 flex items-center gap-1 border-t pt-3 text-muted-foreground">
            <span className="mr-auto">{acts.length > 0 ? "Download the current schedule to change it" : "Download an example with your stages"}</span>
            {FORMATS.map((format) => (
              <Button key={format} variant="ghost" size="sm" onClick={() => void write(format)}>
                <Download aria-hidden /> {format}
              </Button>
            ))}
          </div>
        </div>
      )}
    </Dialog>
  );
}
