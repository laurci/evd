import { useState } from "react";
import { Film, ImagePlus, Info, Loader2, Play, X } from "lucide-react";
import type { MediaItem } from "@evd/sdk";
import { EmptyState } from "@/components/empty-state";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Dialog } from "@/components/ui/dialog";
import { FileButton } from "@/components/ui/file-button";
import { api } from "@/lib/api";
import { formatClock, formatDay } from "@/lib/format";
import { MEDIA_FILES, MEDIA_RULES, storiesFrom } from "@/lib/media";
import type { Act } from "@/lib/schedule";
import { cn } from "@/lib/utils";

export interface Upload {
  id: number;
  actId: number;
  name: string;
  /** Unset until it has failed. */
  problem?: string;
}

function Rules() {
  return (
    <span className="group relative flex">
      <button type="button" aria-label="What files need" aria-describedby="media-rules" className="rounded-full text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring">
        <Info aria-hidden className="size-4.5" />
      </button>
      <span
        id="media-rules"
        role="tooltip"
        className="invisible absolute top-full right-0 z-10 mt-2 w-80 rounded-lg border bg-popover p-4 text-sm text-popover-foreground opacity-0 shadow-lg transition-opacity group-focus-within:visible group-focus-within:opacity-100 group-hover:visible group-hover:opacity-100"
      >
        <span className="flex gap-4">
          <span aria-hidden className="grid aspect-9/16 h-24 shrink-0 place-items-center rounded-md border-2 border-dashed border-input text-xs text-muted-foreground tabular-nums">
            9:16
          </span>
          <span className="flex flex-col gap-1.5">
            {MEDIA_RULES.map((rule) => (
              <span key={rule}>{rule}</span>
            ))}
          </span>
        </span>
      </span>
    </span>
  );
}

function Preview({ item: { id, files }, artist, onClose }: { item: MediaItem; artist: string; onClose: () => void }) {
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);

  async function remove(close: () => void) {
    setFailed(false);
    setBusy(true);
    try {
      await api.media.delete({ id });
      close();
    } catch {
      setFailed(true);
      setBusy(false);
    }
  }

  return (
    <Dialog title={artist} className="w-fit" onClose={onClose}>
      {(close) => (
        <div className="flex flex-col gap-4 text-sm">
          {files?.kind.case === "video" ? (
            <video src={files.kind.value} poster={files.cover} controls autoPlay loop playsInline className="aspect-9/16 h-[min(38rem,calc(100svh-12rem))] self-center rounded-lg bg-black" />
          ) : (
            <img src={files?.kind.value} alt="" className="aspect-9/16 h-[min(38rem,calc(100svh-12rem))] self-center rounded-lg bg-black object-cover" />
          )}
          {failed && (
            <p role="alert" className="text-destructive">
              Couldn't delete it. Check your connection and try again.
            </p>
          )}
          <div className="flex justify-between gap-2">
            <Button variant="destructive" disabled={busy} onClick={() => void remove(close)}>
              {busy ? "Deleting…" : "Delete"}
            </Button>
            <Button variant="ghost" onClick={close}>
              Close
            </Button>
          </div>
        </div>
      )}
    </Dialog>
  );
}

/** When people get it, for under the name of the show. */
function whenItAppears(act: Act): string {
  const from = storiesFrom(act);
  return from > new Date()
    ? `In the stories of people who were there from ${formatDay(from)}, ${formatClock(from)}`
    : "In the stories of people who were there";
}

/** What was uploaded for one show. Files can also be dropped on it. */
export function MediaPanel({ act, stage, items, uploads, onFile, onDismiss, onChange }: {
  act: Act;
  stage: string;
  items: MediaItem[];
  uploads: Upload[];
  onFile: (file: File) => void;
  onDismiss: (id: number) => void;
  onChange: () => void;
}) {
  const [open, setOpen] = useState<MediaItem>();
  const [isOver, setIsOver] = useState(false);
  const failed = uploads.filter(({ problem }) => problem);
  const waiting = uploads.filter(({ problem }) => !problem);

  return (
    <Card
      className={cn("max-h-full min-h-96 gap-5 pb-0 transition-colors", isOver && "border-highlight bg-accent")}
      onDragOver={(e) => {
        e.preventDefault();
        setIsOver(true);
      }}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setIsOver(false);
      }}
      onDrop={(e) => {
        e.preventDefault();
        setIsOver(false);
        for (const file of e.dataTransfer.files) onFile(file);
      }}
    >
      <div className="flex items-start justify-between gap-4 px-5">
        <div className="min-w-0">
          <h2 className="truncate text-xl font-bold [font-stretch:115%]">{act.artist}</h2>
          <p className="mt-1 text-sm text-muted-foreground">
            {stage}, {formatClock(act.from)} – {formatClock(act.to)}. {whenItAppears(act)}.
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-3">
          <Rules />
          <FileButton label="Add photos and videos" accept={MEDIA_FILES} multiple onPick={onFile} />
        </div>
      </div>

      {failed.length > 0 && (
        <ul role="alert" className="mx-5 flex flex-col gap-1 rounded-md border border-destructive/60 p-3 text-sm">
          {failed.map(({ id, name, problem }) => (
            <li key={id} className="flex items-start justify-between gap-3">
              <span className="wrap-anywhere">
                <span className="font-medium">{name}</span> {problem}
              </span>
              <button type="button" aria-label={`Dismiss ${name}`} className="rounded-sm p-0.5 text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring" onClick={() => onDismiss(id)}>
                <X aria-hidden className="size-4" />
              </button>
            </li>
          ))}
        </ul>
      )}

      {items.length + waiting.length === 0 ? (
        <EmptyState icon={ImagePlus} title="Nothing here yet" description="Drop portrait photos and short videos of this show here. Everyone who was there gets a few of them, so add plenty." />
      ) : (
        <ul className="grid min-h-0 grid-cols-[repeat(auto-fill,minmax(8.5rem,1fr))] gap-3 overflow-y-auto px-5 pt-1 pb-5">
          {waiting.map(({ id, name }, i) => (
            <li key={`upload-${id}`} className="flex aspect-9/16 flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-input p-3 text-center text-xs text-muted-foreground">
              {i === 0 ? <Loader2 aria-hidden className="size-5 animate-spin" /> : <Film aria-hidden className="size-5 opacity-50" />}
              <span className="line-clamp-3 wrap-anywhere">{name}</span>
              <span>{i === 0 ? "Uploading…" : "Waiting"}</span>
            </li>
          ))}
          {items.map((item) => (
            <li key={item.id}>
              <button
                type="button"
                aria-label={item.files?.kind.case === "video" ? "Open video" : "Open photo"}
                className="group relative block aspect-9/16 w-full overflow-hidden rounded-lg bg-muted outline-none focus-visible:ring-2 focus-visible:ring-ring"
                onClick={() => setOpen(item)}
              >
                <img src={item.files?.cover} alt="" loading="lazy" className="size-full object-cover transition-transform duration-300 ease-(--ease-out-soft) group-hover:scale-105" />
                {item.files?.kind.case === "video" && (
                  <span className="absolute top-2 right-2 grid size-6 place-items-center rounded-full bg-black/60 text-white">
                    <Play aria-hidden className="size-3 fill-current" />
                  </span>
                )}
              </button>
            </li>
          ))}
        </ul>
      )}
      {open && (
        <Preview
          item={open}
          artist={act.artist}
          onClose={() => {
            setOpen(undefined);
            onChange();
          }}
        />
      )}
    </Card>
  );
}
