import { useEffect, useRef, useState } from "react";
import { Box, CircleSlash, Map as MapIcon, Minus, MonitorX, Plus } from "lucide-react";
import { Link } from "react-router";
import type { Place } from "@evd/sdk";
import { EmptyState } from "@/components/empty-state";
import { Button } from "@/components/ui/button";
import { Rolling } from "@/components/ui/rolling";
import { useLiveEvents } from "@/lib/events";
import type { FestivalMap } from "@/lib/festival-map";
import { placeUrl } from "@/lib/insights-view";
import { readMapModel } from "@/lib/map-model";
import { createFestivalScene, type FestivalScene, type Layer } from "@/lib/map-scene";
import { iconOf } from "@/lib/place-icons";
import { cn } from "@/lib/utils";

export interface MapPin extends Pick<Place, "id" | "name" | "kind" | "icon" | "x" | "y" | "online"> {
  /** Shown next to the name. */
  value?: string;
  /** Shown after the name on hover. */
  detail: string;
}

export interface MapSceneProps {
  map: FestivalMap | null;
  pins: MapPin[];
  layer: Layer;
  /** Whoever of these goes to another place walks there on the map. */
  people?: ReadonlySet<string>;
  /** Gets the pin under the pointer or focus, then undefined. */
  onPoint?: (id: number | undefined) => void;
}

function PinLabel({ pin: { name, value, detail, online, icon, kind } }: { pin: MapPin }) {
  const { Icon } = iconOf({ icon, kind });
  return (
    <>
      <span className="flex items-center gap-1.5 rounded-full border bg-card/90 py-0.5 pr-2.5 pl-1.5 whitespace-nowrap shadow-md group-focus-visible:ring-2 group-focus-visible:ring-ring">
        <Icon aria-hidden className="size-3.5" />
        <span className={cn(value !== undefined && "text-muted-foreground")}>{name}</span>
        {value !== undefined && (
          <span className="font-semibold tabular-nums">
            <Rolling text={value} />
          </span>
        )}
        {!online && <CircleSlash role="img" aria-label="Basestation offline" className="size-3 text-muted-foreground" />}
      </span>
      <span
        role="tooltip"
        className="pointer-events-none absolute bottom-full left-1/2 mb-1 hidden -translate-x-1/2 rounded-md border bg-popover px-2.5 py-1.5 whitespace-nowrap shadow-lg group-hover:block group-focus-visible:block"
      >
        <span className="font-semibold">{name}</span>{" "}
        <span className="text-muted-foreground">
          {detail}
          {!online && ", basestation offline"}
        </span>
      </span>
    </>
  );
}

/** Scrolling the page wins over zooming the map. Pinching always zooms. */
function leaveScrollingAlone(event: WheelEvent) {
  const page = (event.currentTarget as HTMLElement).closest("main");
  if (!event.ctrlKey && page && page.scrollHeight > page.clientHeight) event.stopPropagation();
}

/** The festival as a model you can turn around, with data on its ground and pins that lead to its places. Fills its parent. */
export default function MapScene({ map, pins, layer, people, onPoint }: MapSceneProps) {
  const host = useRef<HTMLDivElement>(null);
  const labels = useRef(new Map<number, HTMLLIElement>());
  const [scene, setScene] = useState<FestivalScene | null>(null);
  const [isBroken, setIsBroken] = useState(false);
  const [view, setView] = useState<"above" | "side">("side");
  const { onMove } = useLiveEvents();

  useEffect(() => {
    const element = host.current;
    if (!element) return;
    let isGone = false;
    let made: FestivalScene | undefined;
    element.addEventListener("wheel", leaveScrollingAlone, { capture: true });
    createFestivalScene(element, readMapModel(map), (id, { x, y, depth, foot }) => {
      const label = labels.current.get(id);
      if (!label) return;
      label.style.transform = `translate(${x}px, ${y}px) translate(-50%, -100%)`;
      label.style.zIndex = String(Math.round((1 - depth) * 100_000));
      label.style.setProperty("--foot-x", `${foot.x - x}px`);
      label.style.setProperty("--foot-y", `${foot.y - y}px`);
      label.style.visibility = "visible";
    }).then(
      (created) => {
        made = created;
        if (isGone) created.dispose();
        else setScene(created);
      },
      () => {
        if (!isGone) setIsBroken(true);
      },
    );
    return () => {
      isGone = true;
      element.removeEventListener("wheel", leaveScrollingAlone, { capture: true });
      made?.dispose();
      setScene(null);
    };
  }, [map]);

  const signature = JSON.stringify({ pins: pins.map(({ id, x, y }) => ({ id, x, y })), layer });
  useEffect(() => {
    const shown = JSON.parse(signature) as Pick<MapSceneProps, "pins" | "layer">;
    scene?.show(shown.pins, shown.layer);
  }, [scene, signature]);

  const walking = useRef(people);
  useEffect(() => {
    walking.current = people;
  }, [people]);
  useEffect(
    () =>
      onMove(({ bracelet, fromPlace, toPlace }) => {
        if (fromPlace !== undefined && toPlace !== undefined && walking.current?.has(bracelet)) scene?.walk(fromPlace, toPlace);
      }),
    [onMove, scene],
  );

  if (isBroken) {
    return <EmptyState icon={MonitorX} title="Can't draw the map" description="This browser has no WebGL. Turn on hardware acceleration, or open the dashboard in another browser." />;
  }
  return (
    <>
      <div ref={host} className={cn("absolute inset-0 transition-opacity duration-500", !scene && "opacity-0")} />
      <ul className={cn("pointer-events-none absolute inset-0 text-xs transition-opacity delay-500 duration-500", !scene && "opacity-0")}>
        {pins.map((pin) => (
          <li
            key={pin.id}
            ref={(element) => {
              if (element) labels.current.set(pin.id, element);
              else labels.current.delete(pin.id);
            }}
            className="pointer-events-auto invisible absolute top-0 left-0 hover:z-[200000]! has-focus-visible:z-[200000]!"
            onPointerEnter={() => onPoint?.(pin.id)}
            onPointerLeave={() => onPoint?.(undefined)}
            onFocus={() => onPoint?.(pin.id)}
            onBlur={() => onPoint?.(undefined)}
          >
            {/* The circle is where the pin stands on the ground, so that the place itself can be picked as well. */}
            <Link
              to={placeUrl(pin.id)}
              draggable={false}
              className="group block outline-none before:absolute before:top-full before:left-1/2 before:size-11 before:rounded-full before:transition-colors before:[translate:calc(-50%+var(--foot-x))_calc(-50%+var(--foot-y))] hover:before:bg-foreground/15"
            >
              <PinLabel pin={pin} />
            </Link>
          </li>
        ))}
      </ul>
      <div className="absolute top-0 right-0 flex rounded-md border bg-card/90">
        <Button variant="ghost" size="icon" aria-label="Zoom out" title="Zoom out" onClick={() => scene?.zoom(1.35)}>
          <Minus aria-hidden />
        </Button>
        <Button variant="ghost" size="icon" aria-label="Zoom in" title="Zoom in" onClick={() => scene?.zoom(0.74)}>
          <Plus aria-hidden />
        </Button>
        <Button
          variant="ghost"
          onClick={() => {
            const next = view === "side" ? "above" : "side";
            setView(next);
            scene?.look(next);
          }}
        >
          {view === "side" ? <MapIcon aria-hidden /> : <Box aria-hidden />}
          {view === "side" ? "From above" : "3D"}
        </Button>
      </div>
    </>
  );
}
