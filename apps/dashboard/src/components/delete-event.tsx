import { useId, useRef, useState, type FormEvent } from "react";
import { useNavigate } from "react-router";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useFestivals } from "@/lib/festivals";

/** The way it's shown: a page draws many spaces as one. */
const asShown = (name: string) => name.normalize().replace(/\s+/g, " ").trim();

/** Deletes the current event, once someone has typed its name. */
export function DeleteEvent() {
  const { all, current, remove } = useFestivals();
  const navigate = useNavigate();
  const dialog = useRef<HTMLDialogElement>(null);
  const id = useId();
  const [typed, setTyped] = useState("");
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const isOnly = all.length === 1;
  const isConfirmed = asShown(typed) === asShown(current.name);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!isConfirmed) return;
    setBusy(true);
    setFailed(false);
    try {
      await remove();
      void navigate("/");
    } catch {
      setFailed(true);
      setBusy(false);
    }
  }

  return (
    <div className="flex items-center justify-between gap-8 rounded-xl border border-destructive/50 p-5">
      <div className="flex min-w-0 flex-col gap-1 text-sm">
        <h3 className="font-medium">Delete this event</h3>
        <p id={`${id}-why`} className="text-muted-foreground">
          {isOnly
            ? "This is your only event. Create another one before you delete it."
            : "Everything about it is gone for good: its map, places and schedule, the people who signed up, their groups, and its merchants and payments."}
        </p>
      </div>
      <Button
        variant="destructive"
        className="shrink-0"
        disabled={isOnly}
        aria-describedby={`${id}-why`}
        onClick={() => dialog.current?.showModal()}
      >
        Delete event
      </Button>
      <dialog
        ref={dialog}
        aria-labelledby={`${id}-title`}
        className="m-auto w-[30rem] rounded-xl border bg-card p-5 text-sm text-card-foreground shadow-lg animate-in fade-in slide-in-from-bottom-4 duration-300 backdrop:animate-in backdrop:bg-black/60 backdrop:fade-in"
        onClose={() => {
          setTyped("");
          setFailed(false);
        }}
      >
        <form className="flex flex-col gap-4" onSubmit={(e) => void submit(e)}>
          <div className="flex flex-col gap-1">
            <h2 id={`${id}-title`} className="text-lg font-bold wrap-anywhere [font-stretch:115%]">
              Delete {current.name}?
            </h2>
            <p className="text-muted-foreground">
              This deletes its map, schedule, people, merchants and payments for everyone, and you can't undo it. Its app can't sign anyone in after this. Its basestations and bracelets are free for another event.
            </p>
          </div>
          <label className="flex flex-col gap-1.5">
            <span className="wrap-anywhere">
              Type <strong className="select-all">{current.name}</strong> to confirm
            </span>
            <Input autoFocus autoComplete="off" autoCapitalize="off" spellCheck={false} value={typed} onChange={(e) => setTyped(e.target.value)} />
          </label>
          {failed && (
            <p role="alert" className="text-destructive">
              Couldn't delete the event. Check your connection and try again.
            </p>
          )}
          <div className="flex gap-2">
            <Button type="submit" variant="destructive" disabled={!isConfirmed || busy}>
              {busy ? "Deleting…" : "Delete event"}
            </Button>
            <Button type="button" variant="ghost" onClick={() => dialog.current?.close()}>
              Cancel
            </Button>
          </div>
        </form>
      </dialog>
    </div>
  );
}
