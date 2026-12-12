import { cn } from "@/lib/utils";

export function Ridge({ className }: { className?: string }) {
  return (
    <svg viewBox="0 0 100 24" fill="none" aria-hidden className={cn("overflow-visible stroke-highlight", className)}>
      <path
        d="M0 18.7 14 12l7 2.4L39 1.9l11 8.2 7-2.9 15 9.6 11-5.3 17 9.1"
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function Wordmark({ name, className }: { name: string; className?: string }) {
  return (
    <div className={cn("font-black leading-[0.95] tracking-tight break-words [font-stretch:125%]", className)}>{name}</div>
  );
}
