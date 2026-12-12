import { Card } from "@/components/ui/card";

export function StatTile({ label, value, hint }: { label: string; value: string; hint: string }) {
  return (
    <Card className="gap-1 px-5 py-4">
      <div className="text-sm text-muted-foreground">{label}</div>
      <div className="text-3xl font-semibold">{value}</div>
      <div className="text-xs text-muted-foreground">{hint}</div>
    </Card>
  );
}
