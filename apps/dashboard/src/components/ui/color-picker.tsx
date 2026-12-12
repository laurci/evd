import { useEffect, useId, useState } from "react";
import { HexColorPicker } from "react-colorful";
import { Input } from "@/components/ui/input";
import { parseHex } from "@/lib/branding";

/** A swatch that opens a color picker. `value` is "#rrggbb". */
export function ColorPicker({ label, hint, value, onChange }: {
  label: string;
  hint: string;
  value: string;
  onChange: (value: string) => void;
}) {
  const id = useId();
  const [typed, setTyped] = useState(value);

  useEffect(() => setTyped(value), [value]);

  return (
    <div className="flex flex-col gap-1.5 text-sm">
      <span id={`${id}-label`}>{label}</span>
      <button
        type="button"
        id={`${id}-button`}
        popoverTarget={`${id}-panel`}
        aria-labelledby={`${id}-label ${id}-button`}
        aria-describedby={`${id}-hint`}
        className="flex h-9 items-center gap-2.5 rounded-md border border-input px-2 text-left outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring"
      >
        <span aria-hidden className="size-5 rounded-sm border border-foreground/25" style={{ background: value }} />
        <span className="font-mono text-xs">{value}</span>
      </button>
      <span id={`${id}-hint`} className="text-xs text-muted-foreground">
        {hint}
      </span>
      <div
        id={`${id}-panel`}
        popover="auto"
        aria-label={label}
        className="inset-auto m-0 my-1.5 rounded-lg border bg-popover p-3 text-popover-foreground shadow-lg [position-area:bottom_span-right] [position-try-fallbacks:flip-block]"
      >
        <HexColorPicker color={value} onChange={onChange} />
        <Input
          aria-label={`${label} as a hex code`}
          autoComplete="off"
          spellCheck={false}
          className="mt-3 font-mono text-xs"
          value={typed}
          onChange={(e) => {
            setTyped(e.target.value);
            const color = parseHex(e.target.value);
            if (color) onChange(color);
          }}
          onBlur={() => setTyped(value)}
          onKeyDown={(e) => {
            if (e.key !== "Enter") return;
            e.preventDefault();
            e.currentTarget.closest<HTMLElement>("[popover]")?.hidePopover();
          }}
        />
      </div>
    </div>
  );
}
