// The menu at the end of the bar, for what is not about one of its sections: the settings, what
// Grev is, and closing the book.

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import { Button, Menu, MenuItem, MenuTrigger, Popover } from "react-aria-components";
import { Icon } from "../components/Icon";
import { useT } from "../i18n";
import { AboutDrawer } from "../screens/welcome/AboutDrawer";
import { keys, useEngine, useProblems } from "./context";

export function MoreMenu() {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const navigate = useNavigate();
  const t = useT();
  const [aboutOpen, setAboutOpen] = useState(false);

  const close = useMutation({
    mutationFn: () => engine.closeBook(),
    onSuccess: (session) => {
      queryClient.setQueryData(keys.session, session);
      queryClient.removeQueries({ queryKey: keys.book });
    },
    onError: problems.report,
  });

  return (
    <>
      <MenuTrigger>
        <Button className="bar-button" isDisabled={close.isPending}>
          {t("more.label")}
          <Icon name="chevronDown" size={18} />
        </Button>
        <Popover className="menu-popover" placement="bottom end">
          <Menu
            className="menu"
            aria-label={t("more.label")}
            onAction={(chosen) => {
              if (chosen === "settings") {
                void navigate({ to: "/settings" });
              } else if (chosen === "about") {
                setAboutOpen(true);
              } else {
                close.mutate();
              }
            }}
          >
            <MenuItem id="settings" className="menu-item">
              {t("appSettings.title")}
            </MenuItem>
            <MenuItem id="about" className="menu-item">
              {t("about.title")}
            </MenuItem>
            {engine.canChooseBook && (
              <MenuItem id="close" className="menu-item">
                {t("book.close")}
              </MenuItem>
            )}
          </Menu>
        </Popover>
      </MenuTrigger>
      <AboutDrawer isOpen={aboutOpen} onClose={() => setAboutOpen(false)} />
    </>
  );
}
