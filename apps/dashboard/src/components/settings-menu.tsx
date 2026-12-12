import { useId, useState } from "react";
import { LogOut, Pencil, Plus, Settings } from "lucide-react";
import { useNavigate } from "react-router";
import { EventDialog } from "@/components/event-dialog";
import { Button } from "@/components/ui/button";
import { Menu, MenuItem } from "@/components/ui/menu";
import { logout } from "@/lib/api";
import { EVD_COLORS } from "@/lib/branding";
import { useFestivals } from "@/lib/festivals";

export function SettingsMenu() {
  const { current, create, update } = useFestivals();
  const navigate = useNavigate();
  const menu = useId();
  const [dialog, setDialog] = useState<"create" | "edit" | null>(null);
  const close = () => setDialog(null);

  return (
    <div className="group/settings shrink-0">
      <Button variant="ghost" size="icon" className="-mr-2.5" popoverTarget={menu} aria-label="Settings" title="Settings">
        <Settings aria-hidden className="size-5! transition-transform duration-300 group-hover/settings:rotate-45 group-has-[:popover-open]/settings:rotate-90" />
      </Button>
      <Menu id={menu} label="Settings" align="end">
        <li>
          <MenuItem onSelect={() => setDialog("create")}>
            <Plus aria-hidden /> Create new event
          </MenuItem>
        </li>
        <li>
          <MenuItem onSelect={() => setDialog("edit")}>
            <Pencil aria-hidden /> Edit current event
          </MenuItem>
        </li>
        <li role="separator" className="-mx-1 my-1 border-t" />
        <li>
          <MenuItem onSelect={() => void logout()}>
            <LogOut aria-hidden /> Sign out
          </MenuItem>
        </li>
      </Menu>
      {dialog === "create" && (
        <EventDialog
          title="New event"
          description="It starts with an empty map. Sign-ups, bracelets and groups are shared by all your events."
          action="Create event"
          initial={{ name: "", ...EVD_COLORS, logo: undefined }}
          onSave={async (look) => {
            await create(look);
            void navigate("/");
          }}
          onClose={close}
        />
      )}
      {dialog === "edit" && (
        <EventDialog
          title="Edit event"
          description="Everyone sees the new look the next time they open the dashboard."
          action="Save changes"
          initial={current}
          onSave={update}
          onClose={close}
        />
      )}
    </div>
  );
}
