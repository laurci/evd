import { useNavigate } from "react-router";
import { EventForm } from "@/components/event-form";
import { Dialog } from "@/components/ui/dialog";
import { EVD_COLORS } from "@/lib/branding";
import { useFestivals } from "@/lib/festivals";

/** Open for as long as it is rendered. */
export function NewEventDialog({ onClose }: { onClose: () => void }) {
  const { create } = useFestivals();
  const navigate = useNavigate();

  return (
    <Dialog title="New event" description="It starts empty. Every event has its own app, people, map, schedule and payments." onClose={onClose}>
      {(close) => (
        <EventForm
          action="Create event"
          initial={{ name: "", ...EVD_COLORS }}
          onSave={async (look) => {
            await create(look);
            void navigate("/");
            close();
          }}
          onCancel={close}
        />
      )}
    </Dialog>
  );
}
