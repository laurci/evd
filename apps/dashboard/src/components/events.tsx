import { useId, useRef, useState, type FormEvent } from "react";
import { Check, ChevronsUpDown, Plus } from "lucide-react";
import { useNavigate } from "react-router";
import { Wordmark } from "@/components/brand";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useFestivals } from "@/lib/festivals";

const MAX_NAME = 40;

export function EventSwitcher() {
  const { all, current, switchTo } = useFestivals();
  const menu = useId();

  return (
    <>
      <button
        type="button"
        popoverTarget={menu}
        title="Switch event"
        className="-mx-2 flex min-w-0 items-center gap-2 rounded-md px-2 py-1.5 outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring"
      >
        <span className="sr-only">Event:</span>
        <Wordmark name={current.name} className="max-w-96 truncate text-base leading-normal" />
        <ChevronsUpDown aria-hidden className="size-4 shrink-0 text-muted-foreground" />
      </button>
      <ul
        id={menu}
        popover="auto"
        aria-label="Events"
        className="inset-auto m-0 mt-1.5 max-h-96 min-w-64 overflow-y-auto rounded-lg border bg-popover p-1 text-sm text-popover-foreground shadow-lg [position-area:bottom_span-right]"
      >
        {all.map((festival) => (
          <li key={festival.id}>
            <button
              type="button"
              popoverTarget={menu}
              popoverTargetAction="hide"
              aria-current={festival.id === current.id || undefined}
              className="group flex w-full items-center justify-between gap-6 rounded-md px-3 py-2 text-left text-muted-foreground outline-none hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset aria-[current]:font-medium aria-[current]:text-foreground"
              onClick={() => switchTo(festival)}
            >
              {festival.name}
              <Check aria-hidden className="invisible size-4 shrink-0 text-highlight group-aria-[current]:visible" />
            </button>
          </li>
        ))}
      </ul>
    </>
  );
}

export function NewEventButton() {
  const { create } = useFestivals();
  const navigate = useNavigate();
  const dialog = useRef<HTMLDialogElement>(null);
  const title = useId();
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (name.trim() === "") {
      setProblem("Give the event a name.");
      return;
    }
    setBusy(true);
    try {
      await create(name.trim());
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
        className="m-auto w-96 rounded-xl border bg-card p-5 text-card-foreground shadow-lg backdrop:bg-black/60"
        onClose={() => {
          setName("");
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
            <Input autoComplete="off" maxLength={MAX_NAME} value={name} onChange={(e) => setName(e.target.value)} />
          </label>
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
