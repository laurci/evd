import { useMemo, useState } from "react";
import { Watch } from "lucide-react";
import type { Bracelet } from "@evd/sdk";
import { paintOf } from "@/lib/avatar";
import { isPaired } from "@/lib/bracelets";
import { useFestivals } from "@/lib/festivals";
import { cn } from "@/lib/utils";

/** Goes next to a name, so screen readers skip it. */
const CIRCLE = "relative inline-flex size-7 shrink-0 items-center justify-center overflow-hidden rounded-full select-none";

/** Someone's picture, or what they get without one in the app: a gradient with the first letter of their name. */
export function Avatar({ name, photoId, className }: { name: string; photoId: string | undefined; className?: string }) {
  const { crowd } = useFestivals();
  const [broken, setBroken] = useState<string>();
  const { background, initial } = useMemo(() => paintOf(name), [name]);
  return (
    <span aria-hidden className={cn(CIRCLE, "text-background", className)} style={{ background }}>
      <svg viewBox="0 0 100 100" className="size-full">
        <text x="50" y="50" dy="0.36em" textAnchor="middle" fontSize="46" fontWeight="700" fill="currentColor">
          {initial}
        </text>
      </svg>
      {photoId !== undefined && photoId !== broken && (
        <img
          src={`${crowd.url}/photos/${photoId}`}
          alt=""
          loading="lazy"
          decoding="async"
          className="absolute inset-0 size-full object-cover"
          onError={() => setBroken(photoId)}
        />
      )}
    </span>
  );
}

/** Nobody's, while the bracelet isn't paired. */
export function WearerAvatar({ bracelet, className }: { bracelet: Bracelet; className?: string }) {
  if (isPaired(bracelet)) return <Avatar name={bracelet.displayName} photoId={bracelet.photoId} className={className} />;
  return (
    <span aria-hidden className={cn(CIRCLE, "border border-dashed border-input text-muted-foreground", className)}>
      <Watch className="size-1/2" />
    </span>
  );
}
