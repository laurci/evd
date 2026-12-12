import { useRef, useState, type FormEvent, type KeyboardEvent, type MouseEvent, type PointerEvent } from "react";
import { Plus, Trash2, Upload } from "lucide-react";
import { PlaceKind, type Festival, type Place } from "@evd/sdk";
import { MapSurface, MarkerIcon, MarkerLabel, markerStyle } from "@/components/festival-map";
import { IconPicker } from "@/components/icon-picker";
import { PageHeader } from "@/components/layout";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Select } from "@/components/ui/select";
import { api } from "@/lib/api";
import { MAP_FILES, uploadMap, type FestivalMap, type Point } from "@/lib/festival-map";
import { useFestivals } from "@/lib/festivals";
import { iconOf } from "@/lib/place-icons";
import { kindLabel, PLACE_KINDS } from "@/lib/places";
import { cn } from "@/lib/utils";

const MAX_NAME = 40;
const MAX_STATION = 65_535;
const DRAG_THRESHOLD_PX = 4;
const CENTRE: Point = { x: 0.5, y: 0.5 };

const ARROWS: Record<string, Point> = {
  ArrowLeft: { x: -1, y: 0 },
  ArrowRight: { x: 1, y: 0 },
  ArrowUp: { x: 0, y: -1 },
  ArrowDown: { x: 0, y: 1 },
};
const NUDGE = 0.005;

interface Fields {
  name: string;
  kind: PlaceKind;
  /** Undefined to use the usual one for `kind`. */
  icon: string | undefined;
  station: string;
}

type Draft = { mode: "new"; at: Point; fields: Fields } | { mode: "edit"; id: number; fields: Fields };

const onMap = ({ x, y }: Point): Point => ({ x: Math.min(Math.max(x, 0), 1), y: Math.min(Math.max(y, 0), 1) });

export function UploadMapButton({ label, variant, onUploaded, onProblem }: {
  label: string;
  variant?: "default" | "outline";
  onUploaded: () => void;
  onProblem: (problem: string) => void;
}) {
  const { current } = useFestivals();
  const input = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);

  async function upload(file: File | undefined) {
    if (!file) return;
    setBusy(true);
    const problem = await uploadMap(file, current.id);
    setBusy(false);
    if (problem) onProblem(problem);
    else onUploaded();
  }

  return (
    <>
      <Button variant={variant} disabled={busy} onClick={() => input.current?.click()}>
        <Upload aria-hidden />
        {busy ? "Uploading…" : label}
      </Button>
      <input
        ref={input}
        type="file"
        accept={MAP_FILES}
        aria-label={label}
        className="hidden"
        onChange={(e) => {
          void upload(e.target.files?.[0]);
          e.target.value = "";
        }}
      />
    </>
  );
}

function Pin({ name, look, at, selected, onSelect, onMove, onDrop }: {
  name: string;
  look: Pick<Place, "icon" | "kind">;
  at: Point;
  selected: boolean;
  onSelect: () => void;
  onMove: (to: Point) => void;
  onDrop: (to: Point) => void;
}) {
  const drag = useRef<{ from: Point; left: number; top: number; to?: Point } | null>(null);
  const moved = useRef(false);

  function follow(event: PointerEvent<HTMLButtonElement>) {
    const map = event.currentTarget.closest("[data-map]")?.getBoundingClientRect();
    if (!drag.current || !map) return;
    const { from, left, top, to } = drag.current;
    const [dx, dy] = [event.clientX - left, event.clientY - top];
    if (!to && Math.hypot(dx, dy) < DRAG_THRESHOLD_PX) return;
    drag.current.to = onMap({ x: from.x + dx / map.width, y: from.y + dy / map.height });
    onMove(drag.current.to);
  }

  function release() {
    const to = drag.current?.to;
    drag.current = null;
    moved.current = to !== undefined;
    if (to) onDrop(to);
  }

  function nudge(event: KeyboardEvent) {
    const arrow = ARROWS[event.key];
    if (!arrow) return;
    event.preventDefault();
    const to = onMap({ x: at.x + arrow.x * NUDGE, y: at.y + arrow.y * NUDGE });
    if (event.type === "keyup") onDrop(at);
    else onMove(to);
  }

  return (
    <button
      type="button"
      aria-pressed={selected}
      aria-label={`${name}. Arrow keys move it.`}
      className={cn("group absolute size-0 touch-none outline-none hover:z-10 focus-visible:z-10", selected && "z-10")}
      style={markerStyle(at)}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        drag.current = { from: at, left: e.clientX, top: e.clientY };
        moved.current = false;
      }}
      onPointerMove={follow}
      onPointerUp={release}
      onPointerCancel={release}
      onKeyDown={nudge}
      onKeyUp={nudge}
      onClick={(e) => {
        e.stopPropagation();
        if (!moved.current) onSelect();
        moved.current = false;
      }}
    >
      <MarkerIcon
        place={look}
        className={cn(
          "size-7 cursor-grab group-active:cursor-grabbing [&_svg]:size-4",
          selected && "border-highlight bg-highlight text-highlight-foreground",
        )}
      />
      <MarkerLabel
        at={at}
        className={cn(
          "mt-1 cursor-grab font-medium group-focus-visible:ring-2 group-focus-visible:ring-ring group-active:cursor-grabbing",
          selected && "border-highlight",
        )}
      >
        {name}
      </MarkerLabel>
    </button>
  );
}

function checkDraft(draft: Draft, everywhere: Place[], festivals: Festival[], current: Festival): string | null {
  if (draft.fields.name.trim() === "") return "Give the place a name.";
  if (draft.mode === "edit") return null;
  const station = Number(draft.fields.station);
  if (!Number.isInteger(station) || station < 1 || station > MAX_STATION) {
    return `The basestation number goes from 1 to ${MAX_STATION}.`;
  }
  const taken = everywhere.find((p) => p.id === station);
  if (!taken) return null;
  if (taken.festivalId === current.id) return `Basestation ${station} is already at ${taken.name}. Use another number.`;
  const other = festivals.find((f) => f.id === taken.festivalId)?.name ?? "another event";
  return `Basestation ${station} is already at ${taken.name}, at ${other}. Use another number, or delete that place first.`;
}

export function MapEditor({ map, places, everywhere, onMapUploaded, reloadPlaces, onDone }: {
  map: FestivalMap | null;
  places: Place[];
  /** Those of other events too, because a basestation can only be at one place. */
  everywhere: Place[];
  onMapUploaded: () => void;
  reloadPlaces: () => Promise<void>;
  onDone: () => void;
}) {
  const { all: festivals, current } = useFestivals();
  const [draft, setDraft] = useState<Draft | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  /** Where pins were dropped, until the API has it. */
  const [dropped, setDropped] = useState<ReadonlyMap<number, Point>>(new Map());

  const editing = draft?.mode === "edit" ? places.find((p) => p.id === draft.id) : undefined;
  const open = draft?.mode === "edit" && !editing ? null : draft;
  const unsaved =
    open !== null &&
    (editing
      ? open.fields.name.trim() !== editing.name || open.fields.kind !== editing.kind || open.fields.icon !== editing.icon
      : open.fields.name.trim() !== "");

  function leave(then: () => void) {
    if (unsaved) {
      setProblem("Save or cancel this place first.");
      return;
    }
    setProblem(null);
    setConfirming(false);
    then();
  }

  function start(at: Point) {
    const used = new Set(everywhere.map((p) => p.id));
    let free = 1;
    while (used.has(free)) free++;
    setDraft({ mode: "new", at, fields: { name: "", kind: PlaceKind.STAGE, icon: undefined, station: String(free) } });
  }

  function clickMap(event: MouseEvent<HTMLDivElement>) {
    const box = event.currentTarget.getBoundingClientRect();
    const at = onMap({ x: (event.clientX - box.left) / box.width, y: (event.clientY - box.top) / box.height });
    if (open?.mode === "new") setDraft({ ...open, at });
    else leave(() => start(at));
  }

  function select(place: Place) {
    if (editing?.id === place.id) return;
    leave(() =>
      setDraft({
        mode: "edit",
        id: place.id,
        fields: { name: place.name, kind: place.kind, icon: place.icon, station: String(place.id) },
      }),
    );
  }

  function close() {
    setDraft(null);
    setConfirming(false);
    setProblem(null);
  }

  async function attempt(action: () => Promise<unknown>, failure: string): Promise<boolean> {
    setProblem(null);
    setBusy(true);
    try {
      await action();
      await reloadPlaces();
      return true;
    } catch {
      setProblem(`${failure} Check your connection and try again.`);
      return false;
    } finally {
      setBusy(false);
    }
  }

  function drop(place: Place, to: Point) {
    const { id, name, kind, icon } = place;
    void attempt(() => api.places.upsert({ id, name, kind, icon, festivalId: current.id, ...to }), `Couldn't move ${name}.`).then(() =>
      setDropped((prev) => (prev.get(id) === to ? new Map([...prev].filter(([key]) => key !== id)) : prev)),
    );
  }

  async function save(event: FormEvent) {
    event.preventDefault();
    if (!open) return;
    const invalid = checkDraft(open, everywhere, festivals, current);
    if (invalid) {
      setProblem(invalid);
      return;
    }
    const { x, y } = open.mode === "new" ? open.at : (dropped.get(open.id) ?? editing ?? CENTRE);
    const { name, kind, icon, station } = open.fields;
    const saved = await attempt(
      () => api.places.upsert({ id: Number(station), name: name.trim(), kind, icon, x, y, festivalId: current.id }),
      "Couldn't save this place.",
    );
    if (saved) close();
  }

  async function remove(place: Place) {
    if (await attempt(() => api.places.delete({ id: place.id }), `Couldn't delete ${place.name}.`)) close();
  }

  async function clear() {
    if (await attempt(() => api.places.clear({ festivalId: current.id }), "Couldn't clear the places.")) close();
  }

  const setFields = (fields: Partial<Fields>) => draft && setDraft({ ...draft, fields: { ...draft.fields, ...fields } });
  const alert = problem && (
    <p role="alert" className="text-sm text-destructive">
      {problem}
    </p>
  );

  return (
    <>
      <PageHeader title="Edit map" description="Click the map to add a place. Drag a point to move it.">
        <div className="flex gap-2">
          <UploadMapButton
            label={map ? "Replace map" : "Upload map"}
            variant="outline"
            onProblem={setProblem}
            onUploaded={() => {
              setProblem(null);
              onMapUploaded();
            }}
          />
          <Button onClick={() => leave(onDone)}>Done</Button>
        </div>
      </PageHeader>
      <div className="grid items-start gap-3 xl:grid-cols-[1fr_22rem]">
        <Card>
          <CardContent>
            <MapSurface map={map} className="cursor-crosshair select-none" onClick={clickMap}>
              {places.map((place) => (
                <Pin
                  key={place.id}
                  name={place.name}
                  look={editing?.id === place.id && open ? open.fields : place}
                  at={dropped.get(place.id) ?? place}
                  selected={editing?.id === place.id}
                  onSelect={() => select(place)}
                  onMove={(to) => setDropped((prev) => new Map(prev).set(place.id, to))}
                  onDrop={(to) => drop(place, to)}
                />
              ))}
              {open?.mode === "new" && (
                <Pin
                  name={open.fields.name.trim() || "New place"}
                  look={open.fields}
                  at={open.at}
                  selected
                  onSelect={() => undefined}
                  onMove={(at) => setDraft({ ...open, at })}
                  onDrop={(at) => setDraft({ ...open, at })}
                />
              )}
            </MapSurface>
          </CardContent>
        </Card>
        {open ? (
          <Card>
            <CardHeader>
              <CardTitle>{editing ? "Edit place" : "New place"}</CardTitle>
              {!editing && <CardDescription>Click the map again to put it somewhere else.</CardDescription>}
            </CardHeader>
            <CardContent>
              <form key={open.mode === "edit" ? open.id : "new"} noValidate className="flex flex-col gap-4" onSubmit={(e) => void save(e)}>
                <label className="flex flex-col gap-1.5 text-sm">
                  Name
                  <Input
                    autoFocus
                    autoComplete="off"
                    maxLength={MAX_NAME}
                    placeholder="Main stage"
                    value={open.fields.name}
                    onChange={(e) => setFields({ name: e.target.value })}
                  />
                </label>
                <label className="flex flex-col gap-1.5 text-sm">
                  Type
                  <Select value={open.fields.kind} onChange={(e) => setFields({ kind: Number(e.target.value) })}>
                    {PLACE_KINDS.map(([kind, label]) => (
                      <option key={kind} value={kind}>
                        {label}
                      </option>
                    ))}
                  </Select>
                </label>
                <IconPicker kind={open.fields.kind} icon={open.fields.icon} onChange={(icon) => setFields({ icon })} />
                {editing ? (
                  <p className="text-sm">
                    Basestation {editing.id}
                    <span className="mt-1 block text-xs text-muted-foreground">
                      To use a different one, delete this place and add it again.
                    </span>
                  </p>
                ) : (
                  <label className="flex flex-col gap-1.5 text-sm">
                    Basestation number
                    <Input
                      type="number"
                      min={1}
                      max={MAX_STATION}
                      value={open.fields.station}
                      onChange={(e) => setFields({ station: e.target.value })}
                    />
                    <span className="text-xs text-muted-foreground">
                      The station ID set in the firmware of the basestation that stands here.
                    </span>
                  </label>
                )}
                {alert}
                {editing && confirming ? (
                  <div className="flex flex-col gap-3 border-t pt-4">
                    <p className="text-sm">Delete {editing.name} from the map?</p>
                    <div className="flex gap-2">
                      <Button type="button" variant="destructive" disabled={busy} onClick={() => void remove(editing)}>
                        Delete place
                      </Button>
                      <Button type="button" variant="ghost" onClick={() => setConfirming(false)}>
                        Keep it
                      </Button>
                    </div>
                  </div>
                ) : (
                  <div className="flex gap-2">
                    <Button type="submit" disabled={busy}>
                      {editing ? "Save" : "Add place"}
                    </Button>
                    <Button type="button" variant="ghost" onClick={close}>
                      Cancel
                    </Button>
                    {editing && (
                      <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="ml-auto text-destructive hover:text-destructive"
                        aria-label={`Delete ${editing.name}`}
                        title="Delete"
                        onClick={() => setConfirming(true)}
                      >
                        <Trash2 aria-hidden />
                      </Button>
                    )}
                  </div>
                )}
              </form>
            </CardContent>
          </Card>
        ) : (
          <Card>
            <CardHeader>
              <CardTitle>Places</CardTitle>
              <CardDescription>
                {places.length === 0 ? "None yet. Click the map where the first one is." : "Pick one to change or delete it."}
              </CardDescription>
            </CardHeader>
            <CardContent className="flex flex-col gap-3">
              {alert}
              {places.length > 0 && (
                <ul className="-mx-2 max-h-[calc(100svh-var(--header)-20rem)] overflow-y-auto text-sm">
                  {[...places]
                    .sort((a, b) => a.name.localeCompare(b.name))
                    .map((place) => ({ place, Icon: iconOf(place).Icon }))
                    .map(({ place, Icon }) => (
                      <li key={place.id}>
                        <button
                          type="button"
                          className="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
                          onClick={() => select(place)}
                        >
                          <Icon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
                          <span className="truncate">{place.name}</span>
                          <span className="ml-auto shrink-0 text-xs text-muted-foreground">
                            {kindLabel(place.kind)}, no. {place.id}
                          </span>
                        </button>
                      </li>
                    ))}
                </ul>
              )}
              {confirming && places.length > 0 ? (
                <div className="flex flex-col gap-3 border-t pt-4">
                  <p className="text-sm">
                    {places.length === 1 ? "Delete the only place" : `Delete all ${places.length} places`} from the map? You can't undo this.
                  </p>
                  <div className="flex gap-2">
                    <Button variant="destructive" disabled={busy} onClick={() => void clear()}>
                      Clear places
                    </Button>
                    <Button variant="ghost" onClick={() => setConfirming(false)}>
                      {places.length === 1 ? "Keep it" : "Keep them"}
                    </Button>
                  </div>
                </div>
              ) : (
                <div className="flex gap-2">
                  <Button variant="outline" onClick={() => leave(() => start(CENTRE))}>
                    <Plus aria-hidden /> Add place
                  </Button>
                  {places.length > 0 && (
                    <Button variant="destructive" onClick={() => setConfirming(true)}>
                      <Trash2 aria-hidden /> Clear places
                    </Button>
                  )}
                </div>
              )}
            </CardContent>
          </Card>
        )}
      </div>
    </>
  );
}
