import { useRef } from "react";
import { Upload } from "lucide-react";
import { Button } from "@/components/ui/button";

export function FileButton({ label, accept, variant, disabled, multiple, onPick }: {
  label: string;
  accept: string;
  variant?: "default" | "outline";
  disabled?: boolean;
  /** `onPick` is called for each of them. */
  multiple?: boolean;
  onPick: (file: File) => void;
}) {
  const input = useRef<HTMLInputElement>(null);
  return (
    <>
      <Button type="button" variant={variant} disabled={disabled} onClick={() => input.current?.click()}>
        <Upload aria-hidden />
        {label}
      </Button>
      <input
        ref={input}
        type="file"
        accept={accept}
        multiple={multiple}
        aria-label={label}
        className="hidden"
        onChange={(e) => {
          for (const file of e.target.files ?? []) onPick(file);
          e.target.value = "";
        }}
      />
    </>
  );
}
