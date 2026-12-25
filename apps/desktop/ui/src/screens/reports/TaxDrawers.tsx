// Choosing what a tax summary counts. For sales tax, VAT or GST: the accounts sales and
// purchases are kept in, and those the tax is kept in. For tax lines: each line of the return,
// by name, with the accounts it adds up. A parent account counts with every account below it.
// What is chosen is kept in the report's address, and saved with it.

import { useQuery } from "@tanstack/react-query";
import { type CSSProperties, type FormEvent, type ReactNode, useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import type { AccountKind, AccountView, TaxLineInput } from "../../engine";
import { useT } from "../../i18n";
import { MONEY_KINDS, offeredAccounts } from "../accounts/offered";

export interface TaxChoice {
  sales: readonly string[];
  purchases: readonly string[];
  tax: readonly string[];
}

function Drawer(props: { open: boolean; onClose: () => void; children: ReactNode }) {
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={props.open}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer">{props.open && props.children}</Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function DrawerHead(props: { title: string; onClose: () => void }) {
  const t = useT();
  return (
    <header>
      <Heading slot="title" level={2}>
        {props.title}
      </Heading>
      <button
        type="button"
        className="btn btn-ghost btn-icon"
        aria-label={t("yearStart.close")}
        onClick={props.onClose}
      >
        <Icon name="close" />
      </button>
    </header>
  );
}

/** The book's accounts of some kinds, to tick, indented as in the chart. */
function Checklist(props: {
  legend: string;
  hint?: string;
  accounts: readonly AccountView[];
  kinds: readonly AccountKind[];
  /** Those counted when the drawer opened: one closed since can still be unticked. */
  chosen: readonly string[];
  ticked: ReadonlySet<string>;
  onTick: (id: string, ticked: boolean) => void;
}) {
  const hintId = useId();
  const shown = offeredAccounts(props.accounts, {
    kinds: props.kinds,
    groups: true,
    chosen: props.chosen,
  });
  return (
    <fieldset
      className="cash-choices tax-choices"
      aria-describedby={props.hint ? hintId : undefined}
    >
      <legend>{props.legend}</legend>
      {props.hint && (
        <p id={hintId} className="field-hint">
          {props.hint}
        </p>
      )}
      {shown.map((account) => (
        <label
          key={account.id}
          className="cash-choice"
          style={{ "--depth": account.depth } as CSSProperties}
        >
          <input
            type="checkbox"
            checked={props.ticked.has(account.id)}
            onChange={(event) => props.onTick(account.id, event.target.checked)}
          />
          <span>{account.name}</span>
        </label>
      ))}
    </fieldset>
  );
}

function toggled(set: ReadonlySet<string>, id: string, on: boolean): ReadonlySet<string> {
  const next = new Set(set);
  if (on) {
    next.add(id);
  } else {
    next.delete(id);
  }
  return next;
}

export function TaxAccountsDrawer(props: {
  open: boolean;
  /** The accounts counted now, by id. */
  chosen: TaxChoice;
  onClose: () => void;
  /** The accounts chosen, or none of them to let the book's own be found again. */
  onChoose: (choice: TaxChoice) => void;
}) {
  return (
    <Drawer open={props.open} onClose={props.onClose}>
      <TaxAccountsForm {...props} />
    </Drawer>
  );
}

function TaxAccountsForm(props: {
  chosen: TaxChoice;
  onClose: () => void;
  onChoose: (choice: TaxChoice) => void;
}) {
  const engine = useEngine();
  const t = useT();
  const formId = useId();
  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  const all = accounts.data?.accounts ?? [];
  const [sales, setSales] = useState<ReadonlySet<string>>(() => new Set(props.chosen.sales));
  const [purchases, setPurchases] = useState<ReadonlySet<string>>(
    () => new Set(props.chosen.purchases),
  );
  const [tax, setTax] = useState<ReadonlySet<string>>(() => new Set(props.chosen.tax));

  function save(event: FormEvent) {
    event.preventDefault();
    props.onChoose({ sales: [...sales], purchases: [...purchases], tax: [...tax] });
    props.onClose();
  }

  return (
    <>
      <DrawerHead title={t("report.tax.title")} onClose={props.onClose} />
      <form id={formId} className="body" onSubmit={save}>
        <p className="muted">{t("report.tax.hint")}</p>
        <Checklist
          legend={t("report.tax.tax")}
          accounts={all}
          kinds={MONEY_KINDS}
          chosen={props.chosen.tax}
          ticked={tax}
          onTick={(id, on) => setTax((current) => toggled(current, id, on))}
        />
        <Checklist
          legend={t("report.tax.sales")}
          accounts={all}
          kinds={["income"]}
          chosen={props.chosen.sales}
          ticked={sales}
          onTick={(id, on) => setSales((current) => toggled(current, id, on))}
        />
        <Checklist
          legend={t("report.tax.purchases")}
          accounts={all}
          kinds={["expense"]}
          chosen={props.chosen.purchases}
          ticked={purchases}
          onTick={(id, on) => setPurchases((current) => toggled(current, id, on))}
        />
      </form>
      <footer>
        <button type="submit" form={formId} className="btn btn-primary">
          {t("report.tax.save")}
        </button>
        <button
          type="button"
          className="btn"
          onClick={() => {
            props.onChoose({ sales: [], purchases: [], tax: [] });
            props.onClose();
          }}
        >
          {t("report.tax.find")}
        </button>
      </footer>
    </>
  );
}

export function TaxLinesDrawer(props: {
  open: boolean;
  lines: readonly TaxLineInput[];
  onClose: () => void;
  onChoose: (lines: TaxLineInput[]) => void;
}) {
  return (
    <Drawer open={props.open} onClose={props.onClose}>
      <TaxLinesForm {...props} />
    </Drawer>
  );
}

function TaxLinesForm(props: {
  lines: readonly TaxLineInput[];
  onClose: () => void;
  onChoose: (lines: TaxLineInput[]) => void;
}) {
  const engine = useEngine();
  const t = useT();
  const formId = useId();
  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  const all = accounts.data?.accounts ?? [];
  const [lines, setLines] = useState<TaxLineInput[]>(() =>
    props.lines.length > 0
      ? props.lines.map((line) => ({ name: line.name, accounts: [...line.accounts] }))
      : [{ name: "", accounts: [] }],
  );
  const [missing, setMissing] = useState(false);

  function save(event: FormEvent) {
    event.preventDefault();
    const kept = lines
      .map((line) => ({ name: line.name.trim(), accounts: line.accounts }))
      .filter((line) => line.name !== "" || line.accounts.length > 0);
    if (kept.some((line) => line.name === "")) {
      setMissing(true);
      return;
    }
    props.onChoose(kept);
    props.onClose();
  }

  const update = (index: number, line: TaxLineInput) =>
    setLines((current) => current.map((old, at) => (at === index ? line : old)));

  return (
    <>
      <DrawerHead title={t("report.lines.title")} onClose={props.onClose} />
      <form id={formId} className="body tax-lines-form" onSubmit={save}>
        <p className="muted">{t("report.lines.hint")}</p>
        {missing && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{t("error.report.line_name_required")}</span>
          </div>
        )}
        {lines.map((line, index) => (
          <TaxLineFields
            // biome-ignore lint/suspicious/noArrayIndexKey: lines are edited in place, by place.
            key={index}
            number={index + 1}
            line={line}
            accounts={all}
            onChange={(next) => update(index, next)}
            onRemove={() => setLines((current) => current.filter((_, at) => at !== index))}
          />
        ))}
        <button
          type="button"
          className="btn"
          onClick={() => setLines((current) => [...current, { name: "", accounts: [] }])}
        >
          <Icon name="plus" />
          {t("report.lines.add")}
        </button>
      </form>
      <footer>
        <button type="submit" form={formId} className="btn btn-primary">
          {t("report.lines.save")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("yearStart.cancel")}
        </button>
      </footer>
    </>
  );
}

function TaxLineFields(props: {
  number: number;
  line: TaxLineInput;
  accounts: readonly AccountView[];
  onChange: (line: TaxLineInput) => void;
  onRemove: () => void;
}) {
  const t = useT();
  const nameId = useId();
  const ticked = new Set(props.line.accounts);
  return (
    <section className="tax-line" aria-label={t("report.lines.line", { number: props.number })}>
      <div className="tax-line-head">
        <div className="field">
          <label htmlFor={nameId}>{t("report.lines.name", { number: props.number })}</label>
          <input
            type="text"
            id={nameId}
            value={props.line.name}
            onChange={(event) => props.onChange({ ...props.line, name: event.target.value })}
          />
        </div>
        <button type="button" className="btn btn-ghost" onClick={props.onRemove}>
          <Icon name="trash" />
          {t("report.lines.remove", { number: props.number })}
        </button>
      </div>
      <Checklist
        legend={t("report.lines.accounts")}
        accounts={props.accounts}
        kinds={["income", "expense"]}
        chosen={props.line.accounts}
        ticked={ticked}
        onTick={(id, on) =>
          props.onChange({
            ...props.line,
            accounts: on
              ? [...props.line.accounts, id]
              : props.line.accounts.filter((account) => account !== id),
          })
        }
      />
    </section>
  );
}
