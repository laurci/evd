import { useState, type FormEvent } from "react";
import type { EvdClient, Place } from "@evd/sdk";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { MultiSelect } from "@/components/ui/multi-select";
import { useFestivals } from "@/lib/festivals";
import { cn } from "@/lib/utils";

const MAX_TITLE = 32;
const MAX_BODY = 96;

type Who = "everyone" | "shown" | "places" | "bracelets";
type Recipients = NonNullable<Parameters<EvdClient["messaging"]["send"]>[0]["to"]>;

/** Puts a note on bracelets. `shown` are the bracelets of the people the page lists right now, after its search and filters. */
export function NotifyDialog({ shown, filtered, places, onClose }: { shown: string[]; filtered: boolean; places: Place[]; onClose: () => void }) {
  const { crowd } = useFestivals();
  const [title, setTitle] = useState("");
  const [body, setBody] = useState("");
  const [who, setWho] = useState<Who>(filtered ? "shown" : "everyone");
  const [at, setAt] = useState<string[]>([]);
  const [typed, setTyped] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();
  const [sent, setSent] = useState<number>();

  const typedIds = typed.split(/[\s,]+/).filter((id) => id !== "");

  function recipients(): Recipients {
    switch (who) {
      case "everyone":
        return { kind: { case: "everyone", value: {} } };
      case "shown":
        return { kind: { case: "bracelets", value: { ids: shown } } };
      case "bracelets":
        return { kind: { case: "bracelets", value: { ids: typedIds } } };
      case "places":
        return { kind: { case: "places", value: { ids: at.map(Number) } } };
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (title.trim() === "") return setProblem("Give the note a title.");
    if (who === "places" && at.length === 0) return setProblem("Pick where people are.");
    if (who === "bracelets" && typedIds.length === 0) return setProblem("Paste the bracelet IDs.");
    if (who === "shown" && shown.length === 0) return setProblem("Nobody shown wears a bracelet.");
    setProblem(undefined);
    setBusy(true);
    try {
      const { bracelets } = await crowd.api.messaging.send({
        festivalId: crowd.festivalId,
        notify: { title: title.trim(), body: body.trim() },
        to: recipients(),
      });
      setSent(bracelets);
    } catch (error) {
      setProblem(error instanceof Error && error.message ? error.message.replace(/^\[\w+\]\s*/, "") : "Couldn't send it. Try again.");
    } finally {
      setBusy(false);
    }
  }

  const choice = (value: Who, label: string) => (
    <label className={cn("flex cursor-pointer items-center gap-2 rounded-md border px-3 py-2", who === value && "border-primary bg-accent/50")}>
      <input type="radio" name="who" className="accent-primary" checked={who === value} onChange={() => setWho(value)} />
      {label}
    </label>
  );

  return (
    <Dialog title="Send a notification" description="It buzzes on their bracelets, wherever they are." className="w-[32rem]" onClose={onClose}>
      {(close) =>
        sent !== undefined ? (
          <div className="flex flex-col gap-4 text-sm">
            <p>{sent === 0 ? "Nobody matched, so nothing was sent." : `On its way to ${sent.toLocaleString("en")} bracelet${sent === 1 ? "" : "s"}.`}</p>
            <div>
              <Button onClick={close}>Done</Button>
            </div>
          </div>
        ) : (
          <form noValidate className="flex flex-col gap-4 text-sm" onSubmit={(e) => void submit(e)}>
            <label className="flex flex-col gap-1.5">
              Title
              <Input autoFocus autoComplete="off" maxLength={MAX_TITLE} placeholder="Fireworks tonight" value={title} onChange={(e) => setTitle(e.target.value)} />
            </label>
            <label className="flex flex-col gap-1.5">
              Message
              <textarea
                rows={3}
                maxLength={MAX_BODY}
                placeholder="At 23:00 over the lake. Find a spot by the Main Stage."
                className="rounded-md border bg-transparent px-3 py-2 outline-none focus-visible:ring-2 focus-visible:ring-ring"
                value={body}
                onChange={(e) => setBody(e.target.value)}
              />
              <span className="self-end text-xs text-muted-foreground tabular-nums">{`${body.length}/${MAX_BODY}`}</span>
            </label>
            <fieldset className="flex flex-col gap-2">
              <legend className="mb-1.5">Who gets it</legend>
              {choice("everyone", "Everyone with a bracelet")}
              {filtered && choice("shown", `The ${shown.length.toLocaleString("en")} bracelets that match your search and filters`)}
              {choice("places", "People at a place right now")}
              {who === "places" && (
                <MultiSelect
                  label="Places"
                  options={places.map(({ id, name }) => ({ value: String(id), label: name }))}
                  chosen={at}
                  onChange={setAt}
                />
              )}
              {choice("bracelets", "Specific bracelets")}
              {who === "bracelets" && <Input autoComplete="off" placeholder="E6:D0:AA:00:00:01, E6:D0:AA:00:00:02" className="font-mono" value={typed} onChange={(e) => setTyped(e.target.value)} />}
            </fieldset>
            {problem && (
              <p role="alert" className="wrap-anywhere text-destructive">
                {problem}
              </p>
            )}
            <div className="flex gap-2">
              <Button type="submit" disabled={busy}>
                {busy ? "Sending…" : "Send"}
              </Button>
              <Button type="button" variant="ghost" onClick={close}>
                Cancel
              </Button>
            </div>
          </form>
        )
      }
    </Dialog>
  );
}
