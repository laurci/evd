import { useState, type FormEvent } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useFestivals } from "@/lib/festivals";

const APP_ID = /^[a-z0-9-]+(\.[a-z0-9-]+)+$/i;

const parse = (text: string) => [...new Set(text.split(/[\s,]+/).filter(Boolean))];

/** Which apps sign people up for the current event. */
export function AppSettings() {
  const { all, current, update } = useFestivals();
  const [text, setText] = useState(current.appIds.join(", "));
  const [busy, setBusy] = useState(false);
  const [saved, setSaved] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  function findProblem(appIds: string[]): string | null {
    const invalid = appIds.find((id) => !APP_ID.test(id));
    if (invalid) return `“${invalid}” isn't a bundle ID. They look like com.example.myfestival.`;
    const others = all.filter(({ id }) => id !== current.id);
    const taken = appIds.find((id) => others.some((other) => other.appIds.includes(id)));
    const owner = others.find((other) => taken && other.appIds.includes(taken));
    return owner ? `${taken} is already the app of ${owner.name}.` : null;
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    const appIds = parse(text);
    const found = findProblem(appIds);
    setProblem(found);
    if (found) return;
    setBusy(true);
    try {
      await update({ appIds });
      setText(appIds.join(", "));
      setSaved(true);
    } catch {
      setProblem("Couldn't save the app. Check your connection and try again.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <form noValidate className="flex flex-col gap-4" onSubmit={(e) => void submit(e)}>
      <label className="flex flex-col gap-1.5 text-sm">
        Bundle ID
        <Input
          autoComplete="off"
          autoCapitalize="off"
          spellCheck={false}
          placeholder="com.example.myfestival"
          className="font-mono"
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            setSaved(false);
          }}
        />
        <span className="text-xs text-muted-foreground">
          {current.appIds.length === 0 && "Nobody can sign up for this event until you add its app. "}
          Separate several with commas, such as a test version of the app.
        </span>
      </label>
      {problem && (
        <p role="alert" className="text-sm wrap-anywhere text-destructive">
          {problem}
        </p>
      )}
      <div className="flex items-center gap-3">
        <Button type="submit" disabled={busy}>
          {busy ? "Saving…" : "Save changes"}
        </Button>
        <p role="status" className="text-sm text-muted-foreground">
          {saved && "Saved"}
        </p>
      </div>
    </form>
  );
}
