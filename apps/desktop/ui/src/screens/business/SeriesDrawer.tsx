// Adding a series numbers come from, or changing one: what it numbers, how its numbers are
// written, whether numbering starts again each year, and the number it starts from. One series
// of each kind gives new numbers; making another do so closes the one that did.

import { useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import type { SeriesInput, SeriesKind } from "../../engine";
import { type MessageId, useT } from "../../i18n";
import { SelectField, TextField } from "./ContactDrawer";
import { DrawerHead, ProblemNote, SideDrawer } from "./parts";

export interface SeriesDraft {
  id?: string;
  series: SeriesInput;
}

export const BLANK_SERIES: SeriesInput = {
  kind: "invoice",
  name: "",
  pattern: "INV-{year}-{number:4}",
  yearly: true,
  first: 1,
  active: true,
};

const KINDS: SeriesKind[] = [
  "invoice",
  "credit_note",
  "quote",
  "voucher",
  "bill",
  "customer",
  "supplier",
  "employee",
  "job",
];

export function SeriesDrawer(props: {
  draft: SeriesDraft | null;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  return (
    <SideDrawer isOpen={props.draft !== null} onClose={props.onClose}>
      {props.draft && <SeriesForm {...props} draft={props.draft} />}
    </SideDrawer>
  );
}

function SeriesForm(props: {
  draft: SeriesDraft;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const formId = useId();
  const activeId = useId();
  const [series, setSeries] = useState<SeriesInput>(props.draft.series);
  const [first, setFirst] = useState(String(props.draft.series.first));
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const change = (patch: Partial<SeriesInput>) =>
    setSeries((current) => ({ ...current, ...patch }));
  const editing = props.draft.id !== undefined;

  async function save(event: FormEvent) {
    event.preventDefault();
    setProblem(null);
    setBusy(true);
    try {
      const start = Number.parseInt(first, 10);
      await engine.dispatch({
        type: "saveSeries",
        id: props.draft.id,
        series: { ...series, first: Number.isFinite(start) && start > 0 ? start : 1 },
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(t("series.saved", { name: series.name.trim() }));
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <DrawerHead
        title={
          editing
            ? t("series.title.edit", { name: props.draft.series.name })
            : t("series.title.new")
        }
        onClose={props.onClose}
      />
      <form id={formId} className="body" onSubmit={save}>
        {!editing && (
          <SelectField
            label={t("series.kind")}
            value={series.kind}
            onChange={(kind) => change({ kind: kind as SeriesKind })}
          >
            {KINDS.map((kind) => (
              <option key={kind} value={kind}>
                {t(`seriesKind.${kind}` as MessageId)}
              </option>
            ))}
          </SelectField>
        )}
        <TextField
          label={t("series.name")}
          value={series.name}
          onChange={(name) => change({ name })}
          required
          autoFocus
        />
        <TextField
          label={t("series.pattern")}
          value={series.pattern}
          onChange={(pattern) => change({ pattern })}
          hint={t("series.pattern.hint", {
            number: "{number}",
            padded: "{number:4}",
            year: "{year}",
            short: "{yy}",
          })}
          required
        />
        <label className="check">
          <input
            type="checkbox"
            checked={series.yearly}
            onChange={(event) => change({ yearly: event.target.checked })}
          />
          <span>{t("series.yearly")}</span>
        </label>
        <TextField
          label={t("series.first")}
          value={first}
          onChange={setFirst}
          inputMode="numeric"
        />
        <label className="check">
          <input
            type="checkbox"
            aria-describedby={`${activeId}-hint`}
            checked={series.active}
            onChange={(event) => change({ active: event.target.checked })}
          />
          <span>{t("series.active")}</span>
        </label>
        <span id={`${activeId}-hint`} className="field-hint">
          {t("series.active.hint")}
        </span>
        <ProblemNote problem={problem} />
      </form>
      <footer>
        <button type="submit" form={formId} className="btn btn-primary" disabled={busy}>
          {t("business.save")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("business.cancel")}
        </button>
      </footer>
    </>
  );
}
