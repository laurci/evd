import { useEffect, useId, useRef } from "react";
import { useNavigate } from "react-router";
import { EventForm } from "@/components/event-form";
import { EVD_COLORS } from "@/lib/branding";
import { useFestivals } from "@/lib/festivals";

/** Open for as long as it is rendered. */
export function NewEventDialog({ onClose }: { onClose: () => void }) {
  const { create } = useFestivals();
  const navigate = useNavigate();
  const dialog = useRef<HTMLDialogElement>(null);
  const title = useId();

  useEffect(() => {
    dialog.current?.showModal();
  }, []);

  return (
    <dialog
      ref={dialog}
      aria-labelledby={title}
      className="m-auto w-[30rem] rounded-xl border bg-card p-5 text-card-foreground shadow-lg animate-in fade-in slide-in-from-bottom-4 duration-300 backdrop:animate-in backdrop:bg-black/60 backdrop:fade-in"
      onClose={onClose}
    >
      <div className="mb-4 flex flex-col gap-1">
        <h2 id={title} className="text-lg font-bold [font-stretch:115%]">
          New event
        </h2>
        <p className="text-sm text-muted-foreground">It starts with an empty map. Sign-ups, bracelets and groups are shared by all your events.</p>
      </div>
      <EventForm
        action="Create event"
        initial={{ name: "", ...EVD_COLORS, logo: undefined }}
        onSave={async (look) => {
          await create(look);
          void navigate("/");
          dialog.current?.close();
        }}
        onCancel={() => dialog.current?.close()}
      />
    </dialog>
  );
}
