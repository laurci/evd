import { useState, type FormEvent } from "react";
import { Subject, type Place } from "@evd/sdk";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Select } from "@/components/ui/select";
import { api } from "@/lib/api";
import { useFestivals } from "@/lib/festivals";
import { formatClock, formatDay } from "@/lib/format";
import { dayAfter, startOfDay } from "@/lib/history";
import { atClock, datesOf } from "@/lib/period";
import { loadMedia } from "@/lib/media";
import { calendarDays, problemWith, saveAct, type Act } from "@/lib/schedule";
import { useApi } from "@/lib/use-api";

const MAX_ARTIST = 60;
const HOUR = 60 * 60_000;

export type Draft = Pick<Act, "from"> & Partial<Act>;

/** Adds an artist, or changes the one with the draft's `id`. Open for as long as it is rendered. */
export function ActDialog({ draft, acts, stages, onClose }: { draft: Draft; acts: Act[]; stages: Place[]; onClose: () => void }) {
  const { current } = useFestivals();
  const dates = datesOf(current.period);
  const media = useApi(loadMedia, Subject.MEDIA);
  const uploaded = media.status === "ready" ? media.data.filter(({ performanceId }) => performanceId === draft.id).length : 0;
  const [artist, setArtist] = useState(draft.artist ?? "");
  const [stageId, setStageId] = useState(stages.find(({ id }) => id === draft.stageId)?.id ?? (draft.id ? 0 : (stages[0]?.id ?? 0)));
  const [day, setDay] = useState(startOfDay(draft.from).getTime());
  const [start, setStart] = useState(formatClock(draft.from));
  const [end, setEnd] = useState(formatClock(draft.to ?? new Date(draft.from.getTime() + HOUR)));
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();

  const days = [...new Set([...(dates ? calendarDays(dates) : []).map((day) => day.getTime()), startOfDay(draft.from).getTime()])].sort((a, b) => a - b);
  const from = start && atClock(new Date(day), start);
  const isNextDay = end !== "" && start !== "" && end <= start;
  const to = end && atClock(isNextDay ? dayAfter(new Date(day)) : new Date(day), end);

  async function run(change: () => Promise<unknown>, close: () => void) {
    setProblem(undefined);
    setBusy(true);
    try {
      await change();
      close();
    } catch {
      setProblem("Couldn't save the schedule. Check your connection and try again.");
      setBusy(false);
    }
  }

  function submit(event: FormEvent, close: () => void) {
    event.preventDefault();
    const name = artist.trim();
    if (name === "") return setProblem("Who is playing?");
    if (stageId === 0) return setProblem("Pick a stage.");
    if (!from || !to) return setProblem("Fill in when they start and end.");
    const act = { artist: name, stageId, from, to };
    const others = acts.filter(({ id }) => id !== draft.id);
    const found = problemWith(act, others, dates);
    if (found) return setProblem(`${name} ${found}`);
    void run(() => saveAct(current.id, draft.id ?? 0, act), close);
  }

  return (
    <Dialog title={draft.id ? "Change artist" : "Add an artist"} className="w-[29rem]" onClose={onClose}>
      {(close) => (
        <form noValidate className="flex flex-col gap-4 text-sm" onSubmit={(e) => submit(e, close)}>
          <label className="flex flex-col gap-1.5">
            Artist
            <Input autoFocus autoComplete="off" maxLength={MAX_ARTIST} value={artist} onChange={(e) => setArtist(e.target.value)} />
          </label>
          <label className="flex flex-col gap-1.5">
            Stage
            <Select value={stageId} onChange={(e) => setStageId(Number(e.target.value))}>
              {stageId === 0 && <option value={0}>Pick a stage</option>}
              {stages.map(({ id, name }) => (
                <option key={id} value={id}>
                  {name}
                </option>
              ))}
            </Select>
          </label>
          <div className="grid grid-cols-[1.4fr_1fr_1fr] gap-3">
            <label className="flex flex-col gap-1.5">
              Day
              <Select value={day} onChange={(e) => setDay(Number(e.target.value))}>
                {days.map((day) => (
                  <option key={day} value={day}>
                    {formatDay(new Date(day))}
                  </option>
                ))}
              </Select>
            </label>
            <label className="flex flex-col gap-1.5">
              Starts
              <Input type="time" required className="tabular-nums" value={start} onChange={(e) => setStart(e.target.value)} />
            </label>
            <label className="flex flex-col gap-1.5">
              Ends
              <Input type="time" required className="tabular-nums" value={end} onChange={(e) => setEnd(e.target.value)} />
            </label>
          </div>
          {isNextDay && to && <p className="-mt-2 text-xs text-muted-foreground">Ends after midnight, on {formatDay(to)}.</p>}
          {!!draft.interested && (
            <p className="text-muted-foreground">
              {draft.interested === 1 ? "1 person wants" : `${draft.interested.toLocaleString("en")} people want`} a reminder. A new start time moves it too.
            </p>
          )}
          {uploaded > 0 && (
            <p className="text-muted-foreground">
              Removing them also deletes {uploaded === 1 ? "the photo or video" : `the ${uploaded} photos and videos`} uploaded for this show.
            </p>
          )}
          {problem && (
            <p role="alert" className="wrap-anywhere text-destructive">
              {problem}
            </p>
          )}
          <div className="flex gap-2">
            <Button type="submit" disabled={busy}>
              {busy ? "Saving…" : draft.id ? "Save changes" : "Add artist"}
            </Button>
            <Button type="button" variant="ghost" onClick={close}>
              Cancel
            </Button>
            {draft.id !== undefined && (
              <Button
                type="button"
                variant="destructive"
                className="ml-auto"
                disabled={busy}
                onClick={() => void run(() => api.schedule.delete({ id: draft.id }), close)}
              >
                Remove
              </Button>
            )}
          </div>
        </form>
      )}
    </Dialog>
  );
}
