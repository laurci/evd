import { useId, useRef, useState } from "react";
import { Unlink } from "lucide-react";
import { Button } from "@/components/ui/button";
import { useFestivals } from "@/lib/festivals";

/** Asks first. `onUnpaired` should load who wears what again. */
export function UnpairButton({ bracelet, wearer, onUnpaired, className }: {
  /** Its ID. */
  bracelet: string;
  /** Their name. */
  wearer: string;
  onUnpaired: () => Promise<void>;
  className?: string;
}) {
  const { crowd } = useFestivals();
  const dialog = useRef<HTMLDialogElement>(null);
  const title = useId();
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);

  async function unpair() {
    setBusy(true);
    setFailed(false);
    try {
      await crowd.api.bracelets.unpair({ id: bracelet, festivalId: crowd.festivalId });
      await onUnpaired();
      dialog.current?.close();
    } catch {
      setFailed(true);
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <Button
        variant="ghost"
        size="icon"
        className={className}
        title="Unpair"
        aria-label={`Unpair ${wearer}, ${bracelet}`}
        onClick={() => dialog.current?.showModal()}
      >
        <Unlink aria-hidden />
      </Button>
      <dialog
        ref={dialog}
        aria-labelledby={title}
        className="m-auto w-96 rounded-xl border bg-card p-5 text-left text-sm whitespace-normal text-card-foreground shadow-lg backdrop:bg-black/60"
        onClose={() => setFailed(false)}
      >
        <div className="flex flex-col gap-4">
          <div className="flex flex-col gap-1">
            <h2 id={title} className="text-base font-medium">
              Unpair {wearer}'s bracelet?
            </h2>
            <p className="text-muted-foreground">
              Anyone can pair <span className="font-mono">{bracelet}</span> after this. {wearer} stays in Users with their groups and payments, but
              you'll no longer see where they've been. You can't undo this.
            </p>
          </div>
          {failed && (
            <p role="alert" className="text-destructive">
              Couldn't unpair the bracelet. Check your connection and try again.
            </p>
          )}
          <div className="flex gap-2">
            <Button variant="destructive" disabled={busy} onClick={() => void unpair()}>
              {busy ? "Unpairing…" : "Unpair"}
            </Button>
            <Button variant="ghost" onClick={() => dialog.current?.close()}>
              Cancel
            </Button>
          </div>
        </div>
      </dialog>
    </>
  );
}
