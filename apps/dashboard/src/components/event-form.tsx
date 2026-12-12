import { useId, useState, type FormEvent } from "react";
import { EventLogo, Wordmark } from "@/components/brand";
import { DatesPicker } from "@/components/dates-picker";
import { Badge } from "@/components/ui/badge";
import { Button, buttonVariants } from "@/components/ui/button";
import { ColorPicker } from "@/components/ui/color-picker";
import { FileButton } from "@/components/ui/file-button";
import { Input } from "@/components/ui/input";
import { isTooDark, LOGO_RULES, readLogo, themeOf } from "@/lib/branding";
import type { Look } from "@/lib/festivals";
import { datesOf, toPeriod } from "@/lib/period";

const MAX_NAME = 40;

/** What the dashboard's header will look like. */
function Preview({ look }: { look: Look }) {
  return (
    <div aria-hidden style={themeOf(look)} className="rounded-md border bg-background px-3">
      <div className="flex h-12 items-center gap-3">
        <EventLogo logo={look.logo} className="h-6 max-w-32 shrink-0" />
        <Wordmark name={look.name.trim() || "Your event"} className="min-w-0 truncate text-sm leading-normal" />
        <Badge variant="live">Live</Badge>
        <span className={buttonVariants({ size: "sm", className: "ml-auto" })}>Button</span>
      </div>
      <div className="flex gap-4 text-xs text-muted-foreground">
        <span className="border-b-2 border-highlight pb-2 text-foreground">Overview</span>
        <span>Audience</span>
        <span>Users</span>
      </div>
    </div>
  );
}

/** Everything organizers choose about an event but its map. Without `onCancel` there is no such button. */
export function EventForm({ action, initial, onSave, onCancel }: {
  action: string;
  initial: Look;
  onSave: (look: Look) => Promise<void>;
  onCancel?: () => void;
}) {
  const id = useId();
  const [look, setLook] = useState<Look>(() => ({
    name: initial.name,
    primaryColor: initial.primaryColor,
    highlightColor: initial.highlightColor,
    logo: initial.logo,
    period: initial.period,
  }));
  const [busy, setBusy] = useState(false);
  const [saved, setSaved] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const dates = datesOf(look.period);

  function change(fields: Partial<Look>) {
    setLook((prev) => ({ ...prev, ...fields }));
    setSaved(false);
  }

  async function pickLogo(file: File) {
    const read = await readLogo(file);
    if ("problem" in read) {
      setProblem(read.problem);
      return;
    }
    setProblem(null);
    change({ logo: read.logo });
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    const name = look.name.trim();
    if (name === "") {
      setProblem("Give the event a name.");
      return;
    }
    if (dates && dates.from >= dates.to) {
      setProblem("The event has to end after it starts.");
      return;
    }
    setProblem(null);
    setBusy(true);
    try {
      await onSave({ ...look, name });
      setSaved(true);
    } catch {
      setProblem("Couldn't save the event. Check your connection and try again.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <form noValidate className="flex flex-col gap-4" onSubmit={(e) => void submit(e)}>
      <label className="flex flex-col gap-1.5 text-sm">
        Name
        <Input autoComplete="off" maxLength={MAX_NAME} value={look.name} onChange={(e) => change({ name: e.target.value })} />
      </label>
      <DatesPicker value={dates} onChange={(picked) => change({ period: picked && toPeriod(picked) })} />
      <div className="grid grid-cols-2 gap-4">
        <ColorPicker
          label="Main color"
          hint="Buttons and charts"
          value={look.primaryColor}
          onChange={(primaryColor) => change({ primaryColor })}
        />
        <ColorPicker
          label="Highlight color"
          hint="The current tab and the live badge"
          value={look.highlightColor}
          onChange={(highlightColor) => change({ highlightColor })}
        />
      </div>
      <div role="group" aria-labelledby={`${id}-logo`} aria-describedby={`${id}-logo-rules`} className="flex flex-col gap-1.5 text-sm">
        <span id={`${id}-logo`}>Logo</span>
        <div className="flex gap-2">
          <FileButton
            label={look.logo ? "Replace PNG" : "Upload PNG"}
            accept="image/png"
            variant="outline"
            onPick={(file) => void pickLogo(file)}
          />
          {look.logo && (
            <Button type="button" variant="ghost" onClick={() => change({ logo: undefined })}>
              Remove
            </Button>
          )}
        </div>
        <p id={`${id}-logo-rules`} className="text-xs text-muted-foreground">
          {LOGO_RULES}
        </p>
      </div>
      <div className="flex flex-col gap-1.5">
        <Preview look={look} />
        {(isTooDark(look.primaryColor) || isTooDark(look.highlightColor)) && (
          <p className="text-xs text-muted-foreground">Dark colors are shown a bit lighter, so they stand out on the dark dashboard.</p>
        )}
      </div>
      {problem && (
        <p role="alert" className="text-sm text-destructive">
          {problem}
        </p>
      )}
      <div className="flex items-center gap-2">
        <Button type="submit" disabled={busy}>
          {busy ? "Saving…" : action}
        </Button>
        {onCancel && (
          <Button type="button" variant="ghost" onClick={onCancel}>
            Cancel
          </Button>
        )}
        <p role="status" className="ml-1 text-sm text-muted-foreground">
          {saved && "Saved"}
        </p>
      </div>
    </form>
  );
}
