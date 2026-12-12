import type { CSSProperties } from "react";

const DIGITS = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

/** Text whose digits roll to their new value, like on a scoreboard. They count from the right, so the ones stay the ones. */
export function Rolling({ text }: { text: string }) {
  if (!/\d/.test(text)) return text;
  const parts = text.split(/(\d)/).filter(Boolean);
  return (
    <span className="relative inline-flex">
      <span className="sr-only left-0">{text}</span>
      <span aria-hidden className="inline-flex tabular-nums">
        {parts.map((part, i) =>
          /^\d$/.test(part) ? (
            <span key={parts.length - i} className="h-[1lh] overflow-hidden">
              <span
                style={{ "--digit": part } as CSSProperties}
                className="flex translate-y-[calc(var(--digit)*-10%)] flex-col transition-[translate] duration-700 ease-(--ease-out-soft) starting:translate-y-0"
              >
                {DIGITS.map((digit) => (
                  <span key={digit}>{digit}</span>
                ))}
              </span>
            </span>
          ) : (
            <span key={parts.length - i} className="whitespace-pre">
              {part}
            </span>
          ),
        )}
      </span>
    </span>
  );
}
