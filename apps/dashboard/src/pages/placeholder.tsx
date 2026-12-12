import type { LucideIcon } from "lucide-react";
import { EmptyState } from "@/components/empty-state";
import { PageHeader } from "@/components/layout";
import { Card } from "@/components/ui/card";

export function Placeholder({ icon, title, description }: { icon: LucideIcon; title: string; description: string }) {
  return (
    <>
      <PageHeader title={title} />
      <Card className="border-dashed">
        <EmptyState icon={icon} title="Not built yet" description={description} />
      </Card>
    </>
  );
}
