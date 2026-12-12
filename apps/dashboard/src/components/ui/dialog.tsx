import { useEffect, useId, useRef, type ReactNode } from "react";
import { cn } from "@/lib/utils";

/** Open for as long as it is rendered. `children` get a function that closes it. */
export function Dialog({ title, description, className, onClose, children }: {
  title: string;
  description?: string;
  className?: string;
  onClose: () => void;
  children: (close: () => void) => ReactNode;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const id = useId();

  useEffect(() => {
    dialog.current?.showModal();
  }, []);

  return (
    <dialog
      ref={dialog}
      aria-labelledby={id}
      className={cn(
        "m-auto w-[30rem] rounded-xl border bg-card p-5 text-card-foreground shadow-lg animate-in fade-in slide-in-from-bottom-4 duration-300 backdrop:animate-in backdrop:bg-black/60 backdrop:fade-in",
        className,
      )}
      onClose={onClose}
    >
      <div className="mb-4 flex flex-col gap-1">
        <h2 id={id} className="text-lg font-bold [font-stretch:115%]">
          {title}
        </h2>
        {description && <p className="text-sm text-muted-foreground">{description}</p>}
      </div>
      {children(() => dialog.current?.close())}
    </dialog>
  );
}
