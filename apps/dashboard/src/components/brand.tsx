import { useMemo } from "react";
import { base64Encode } from "@evd/sdk";
import { cn } from "@/lib/utils";

function Ridge({ className }: { className?: string }) {
  return (
    <svg viewBox="0 0 100 24" fill="none" aria-hidden className={cn("overflow-visible stroke-highlight", className)}>
      <path
        d="M0 18.7 14 12l7 2.4L39 1.9l11 8.2 7-2.9 15 9.6 11-5.3 17 9.1"
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
        pathLength={1}
        className="[stroke-dasharray:1] animate-[draw_1.1s_ease-out_both]"
      />
    </svg>
  );
}

/** The event's own logo, or the ridge in its highlight color. */
export function EventLogo({ logo, className }: { logo: Uint8Array | undefined; className?: string }) {
  const src = useMemo(() => logo && `data:image/png;base64,${base64Encode(logo)}`, [logo]);
  return src ? <img src={src} alt="" className={cn("object-contain", className)} /> : <Ridge className={cn("py-1", className)} />;
}

export function Wordmark({ name, className }: { name: string; className?: string }) {
  return (
    <div className={cn("font-black leading-[0.95] tracking-tight break-words [font-stretch:125%]", className)}>{name}</div>
  );
}
