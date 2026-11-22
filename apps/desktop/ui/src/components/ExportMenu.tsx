// Saving what a screen shows as a file: a PDF, an Excel workbook or a CSV file. The screen
// says what goes in the file, in its own words; the engine makes it; the desktop app asks
// where to save it, and a browser downloads it.

import { useState } from "react";
import { Button, Menu, MenuItem, MenuTrigger, Popover } from "react-aria-components";
import { useEngine, useProblems } from "../app/context";
import type { FileFormat, PrintedReport } from "../engine";
import { useT } from "../i18n";
import { Icon } from "./Icon";

const FORMATS: readonly FileFormat[] = ["pdf", "xlsx", "csv"];

export function ExportMenu(props: {
  /** What the file shows, made for the format chosen, and the name to offer it under. */
  prepare: (format: FileFormat) => Promise<{ report: PrintedReport; name: string }>;
  /** Says, in words, where the file went. */
  onSaved: (message: string) => void;
}) {
  const engine = useEngine();
  const problems = useProblems();
  const t = useT();
  const [busy, setBusy] = useState(false);

  async function save(format: FileFormat) {
    setBusy(true);
    try {
      const { report, name } = await props.prepare(format);
      const place = await engine.saveReportFile(
        { format, report },
        name,
        t(`export.${format}` as never),
      );
      if (place !== null) {
        props.onSaved(t("export.saved", { place }));
      }
    } catch (error) {
      problems.report(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <MenuTrigger>
      <Button className="btn" isDisabled={busy}>
        <Icon name="export" />
        {busy ? t("export.making") : t("export.button")}
      </Button>
      <Popover className="menu-popover" placement="bottom end">
        <Menu
          className="menu"
          aria-label={t("export.menu")}
          onAction={(format) => void save(format as FileFormat)}
        >
          {FORMATS.map((format) => (
            <MenuItem key={format} id={format} className="menu-item">
              {t(`export.${format}` as never)}
            </MenuItem>
          ))}
        </Menu>
      </Popover>
    </MenuTrigger>
  );
}
