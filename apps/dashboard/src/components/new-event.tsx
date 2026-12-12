import { useId, useRef, useState, type FormEvent } from "react";
import { Plus } from "lucide-react";
import { useNavigate } from "react-router";
import { EventLogo, Wordmark } from "@/components/brand";
import { Badge } from "@/components/ui/badge";
import { Button, buttonVariants } from "@/components/ui/button";
import { ColorPicker } from "@/components/ui/color-picker";
import { FileButton } from "@/components/ui/file-button";
import { Input } from "@/components/ui/input";
import { EVD_COLORS, isTooDark, readLogo, themeOf } from "@/lib/branding";
import { useFestivals, type NewFestival } from "@/lib/festivals";

const MAX_NAME = 40;

const BLANK: NewFestival = { name: "", ...EVD_COLORS, logo: undefined };

/** What the dashboard's header will look like. */
function Preview({ festival }: { festival: NewFestival }) {
  return (
    <div aria-hidden style={themeOf(festival)} className="rounded-md border bg-background px-3">
      <div className="flex h-12 items-center gap-3">
        <EventLogo logo={festival.logo} className="h-6 max-w-28 shrink-0" />
        <Wordmark name={festival.name.trim() || "Your event"} className="min-w-0 truncate text-sm leading-normal" />
        <Badge variant="live">Live</Badge>
        <span className={buttonVariants({ size: "sm", className: "ml-auto" })}>Button</span>
      </div>
      <div className="flex gap-4 text-xs text-muted-foreground">
        <span className="border-b-2 border-highlight pb-2 text-foreground">Overview</span>
        <span>Audience</span>
        <span>Bracelets</span>
      </div>
    </div>
  );
}

export function NewEventButton() {
  const { create } = useFestivals();
  const navigate = useNavigate();
  const dialog = useRef<HTMLDialogElement>(null);
  const title = useId();
  const [draft, setDraft] = useState(BLANK);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const change = (fields: Partial<NewFestival>) => setDraft((prev) => ({ ...prev, ...fields }));

  async function pickLogo(file: File) {
    const logo = await readLogo(file);
    setProblem(logo ? null : "Couldn't open this logo. It has to be a PNG.");
    if (logo) change({ logo });
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    const name = draft.name.trim();
    if (name === "") {
      setProblem("Give the event a name.");
      return;
    }
    setBusy(true);
    try {
      await create({ ...draft, name });
    } catch {
      setProblem("Couldn't create the event. Check your connection and try again.");
      return;
    } finally {
      setBusy(false);
    }
    dialog.current?.close();
    void navigate("/");
  }

  return (
    <>
      <Button variant="outline" size="sm" onClick={() => dialog.current?.showModal()}>
        <Plus aria-hidden /> New event
      </Button>
      <dialog
        ref={dialog}
        aria-labelledby={title}
        className="m-auto w-[30rem] rounded-xl border bg-card p-5 text-card-foreground shadow-lg backdrop:bg-black/60"
        onClose={() => {
          setDraft(BLANK);
          setProblem(null);
        }}
      >
        <form noValidate className="flex flex-col gap-4" onSubmit={(e) => void submit(e)}>
          <div className="flex flex-col gap-1">
            <h2 id={title} className="font-medium">
              New event
            </h2>
            <p className="text-sm text-muted-foreground">It starts with an empty map. Sign-ups, bracelets and groups are shared by all your events.</p>
          </div>
          <label className="flex flex-col gap-1.5 text-sm">
            Name
            <Input autoComplete="off" maxLength={MAX_NAME} value={draft.name} onChange={(e) => change({ name: e.target.value })} />
          </label>
          <div className="grid grid-cols-2 gap-4">
            <ColorPicker
              label="Main color"
              hint="Buttons and charts"
              value={draft.primaryColor}
              onChange={(primaryColor) => change({ primaryColor })}
            />
            <ColorPicker
              label="Highlight color"
              hint="The current tab and the live badge"
              value={draft.highlightColor}
              onChange={(highlightColor) => change({ highlightColor })}
            />
          </div>
          <div className="flex flex-col gap-1.5 text-sm">
            Logo
            <div className="flex gap-2">
              <FileButton
                label={draft.logo ? "Replace PNG" : "Upload PNG"}
                accept="image/png"
                variant="outline"
                onPick={(file) => void pickLogo(file)}
              />
              {draft.logo && (
                <Button type="button" variant="ghost" onClick={() => change({ logo: undefined })}>
                  Remove
                </Button>
              )}
            </div>
          </div>
          <div className="flex flex-col gap-1.5">
            <Preview festival={draft} />
            {(isTooDark(draft.primaryColor) || isTooDark(draft.highlightColor)) && (
              <p className="text-xs text-muted-foreground">Dark colors are shown a bit lighter, so they stand out on the dark dashboard.</p>
            )}
          </div>
          {problem && (
            <p role="alert" className="text-sm text-destructive">
              {problem}
            </p>
          )}
          <div className="flex gap-2">
            <Button type="submit" disabled={busy}>
              {busy ? "Creating…" : "Create event"}
            </Button>
            <Button type="button" variant="ghost" onClick={() => dialog.current?.close()}>
              Cancel
            </Button>
          </div>
        </form>
      </dialog>
    </>
  );
}
