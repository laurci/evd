import { useEffect, useRef, type ReactNode } from "react";
import { useLocation } from "react-router";
import { AppSettings } from "@/components/app-settings";
import { DeleteEvent } from "@/components/delete-event";
import { EventForm } from "@/components/event-form";
import { PageHeader } from "@/components/layout";
import { MapSettings } from "@/components/map-settings";
import { useFestivals } from "@/lib/festivals";

/** What it's about on the left, the settings on the right. A link to `#id` scrolls to it. */
function Section({ id, title, description, children }: { id: string; title: string; description: string; children: ReactNode }) {
  const { hash } = useLocation();
  const section = useRef<HTMLElement>(null);

  useEffect(() => {
    if (hash === `#${id}`) section.current?.scrollIntoView();
  }, [hash, id]);

  return (
    <section
      ref={section}
      aria-labelledby={`${id}-title`}
      className="grid grid-cols-[16rem_minmax(0,1fr)] gap-12 border-t py-10 first-of-type:border-t-0 first-of-type:pt-0 last-of-type:pb-0"
    >
      <div>
        <h2 id={`${id}-title`} className="text-xl font-extrabold tracking-tight [font-stretch:120%]">
          {title}
        </h2>
        <p className="mt-1 text-sm text-muted-foreground">{description}</p>
      </div>
      {children}
    </section>
  );
}

export function Settings() {
  const { current, update } = useFestivals();
  return (
    <>
      <PageHeader title="Settings" description={`For ${current.name}. Your other events have their own.`} />
      <Section id="general" title="General" description="The event's name, dates, colors and logo. Everyone sees a change the next time they open the dashboard.">
        <div className="max-w-xl">
          <EventForm action="Save changes" initial={current} onSave={update} />
        </div>
      </Section>
      <Section id="app" title="App" description="The app you made for this event. Everyone who signs in with it belongs to this event.">
        <div className="max-w-xl">
          <AppSettings />
        </div>
      </Section>
      <Section id="map" title="Map" description="The map of the grounds, and the places on it where your basestations stand.">
        <MapSettings />
      </Section>
      <Section id="danger" title="Danger zone" description="You can't undo what you do here.">
        <DeleteEvent />
      </Section>
    </>
  );
}
