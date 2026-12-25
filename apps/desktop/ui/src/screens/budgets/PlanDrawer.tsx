// What a budget plans for one account: the same amount each period, or period by period.
// Amounts are written as a person thinks of them, positive for income expected and for
// spending planned alike.

import { useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import type { AccountRef, AccountView, BudgetSummary, CommodityView } from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import { evaluateFigure } from "../../format/entry";
import { describeError, useT } from "../../i18n";
import { offeredAccounts } from "../accounts/offered";
import { periodLabel } from "./periods";

/** What the drawer is opened on. */
export interface PlanTarget {
  budget: BudgetSummary;
  /** The account, where it is a row's; `null` to choose one. */
  account: AccountRef | null;
  /** What is planned now for each period, as canonical decimals; empty for nothing. */
  amounts: readonly string[];
}

type How = "same" | "each";

export function PlanDrawer(props: {
  target: PlanTarget | null;
  /** The accounts that can be chosen, where none is given. */
  accounts: readonly AccountView[];
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={props.target !== null}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer drawer-wide">
          {props.target && <PlanForm {...props} target={props.target} />}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

/** An amount as it is typed: grouped for the reader, a minus kept, nought left blank. */
function typed(amount: string, commodity: CommodityView, locale: string): string {
  if (/^-?0*\.?0*$/.test(amount)) {
    return "";
  }
  const shown = formatAmount(amount, commodity, { locale });
  return shown.negative ? `-${shown.magnitude}` : shown.magnitude;
}

function PlanForm(props: {
  target: PlanTarget;
  accounts: readonly AccountView[];
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  const { budget } = props.target;
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const formId = useId();
  const accountId = useId();
  const sameId = useId();
  const [chosen, setChosen] = useState<string>("");
  const account: AccountRef | AccountView | null =
    props.target.account ?? props.accounts.find((candidate) => candidate.id === chosen) ?? null;
  const commodity = account?.commodity ?? null;

  const planned = props.target.amounts;
  const first = planned[0] ?? "";
  const allSame = planned.every((amount) => amount === first);
  const [how, setHow] = useState<How>(allSame ? "same" : "each");
  const shownOf = (amount: string) =>
    commodity ? typed(amount, commodity, locale) : amount.replace(/^0*\.?0*$/, "");
  const [same, setSame] = useState(() => shownOf(first));
  const [each, setEach] = useState<string[]>(() =>
    Array.from({ length: budget.periods }, (_, index) => shownOf(planned[index] ?? "")),
  );
  const [problem, setProblem] = useState<unknown>(null);
  const [shownProblem, setShownProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  function switchTo(next: How) {
    if (next === how) {
      return;
    }
    if (next === "each") {
      // Every period starts from the one amount, where nothing differs yet.
      if (each.every((amount) => amount === each[0])) {
        setEach(each.map(() => same));
      }
    } else {
      setSame(each[0] ?? "");
    }
    setHow(next);
  }

  async function dispatch(amounts: string[], text: string) {
    if (!account) {
      setShownProblem(t("plan.account.required"));
      return;
    }
    setProblem(null);
    setShownProblem(null);
    setBusy(true);
    try {
      await engine.dispatch({
        type: "setBudgetAmounts",
        budget: budget.id,
        account: account.id,
        amounts,
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(text);
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  function save(event: FormEvent) {
    event.preventDefault();
    if (!account || !commodity) {
      setShownProblem(t("plan.account.required"));
      return;
    }
    const written = how === "same" ? each.map(() => same) : each;
    const amounts: string[] = [];
    for (const text of written) {
      const figure = text.trim() === "" ? "0" : evaluateFigure(text, commodity.scale, locale);
      if (figure === null) {
        setShownProblem(t("plan.invalid"));
        return;
      }
      amounts.push(figure);
    }
    void dispatch(amounts, t("budgets.saved", { account: account.path }));
  }

  const unit = budget.period;
  const income = account?.kind === "income";
  const choices = offeredAccounts(props.accounts, { groups: true });

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {props.target.account
            ? t("plan.title.edit", { account: props.target.account.path })
            : t("plan.title.new")}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("plan.close")}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>

      <form id={formId} className="body budget-form" onSubmit={save}>
        {!props.target.account && (
          <div className="field">
            <label htmlFor={accountId}>{t("plan.account")}</label>
            <select
              id={accountId}
              value={chosen}
              // biome-ignore lint/a11y/noAutofocus: the drawer was opened to choose this.
              autoFocus
              onChange={(event) => setChosen(event.target.value)}
            >
              <option value="">{t("plan.account.choose")}</option>
              {choices.map((candidate) => (
                <option key={candidate.id} value={candidate.id}>
                  {candidate.path}
                </option>
              ))}
            </select>
          </div>
        )}

        <div className="field">
          {/* Seen as a label; heard once, as the choice's legend. */}
          <span className="label" aria-hidden="true">
            {t("plan.how")}
          </span>
          <fieldset className="segmented">
            <legend className="sr-only">{t("plan.how")}</legend>
            <button type="button" aria-pressed={how === "same"} onClick={() => switchTo("same")}>
              {t("plan.same", { unit })}
            </button>
            <button type="button" aria-pressed={how === "each"} onClick={() => switchTo("each")}>
              {t("plan.each", { unit })}
            </button>
          </fieldset>
          {account && (
            <span className="field-hint">
              {t(income ? "plan.hint.income" : "plan.hint.spending")}
            </span>
          )}
        </div>

        {how === "same" ? (
          <div className="field">
            <label htmlFor={sameId}>{t("plan.amount", { unit })}</label>
            <input
              id={sameId}
              type="text"
              inputMode="decimal"
              className="plan-amount"
              // biome-ignore lint/a11y/noAutofocus: opened from an account's row, to write this.
              autoFocus={props.target.account !== null}
              value={same}
              onChange={(event) => setSame(event.target.value)}
            />
          </div>
        ) : (
          <div className="plan-periods">
            {each.map((amount, index) => {
              const label = periodLabel(t, budget, index, locale);
              return (
                // biome-ignore lint/suspicious/noArrayIndexKey: one field for each period, in order.
                <label key={index} className="field">
                  <span>{label}</span>
                  <input
                    type="text"
                    inputMode="decimal"
                    className="plan-amount"
                    aria-label={t("plan.amountFor", { period: label })}
                    value={amount}
                    onChange={(event) =>
                      setEach((current) =>
                        current.map((value, at) => (at === index ? event.target.value : value)),
                      )
                    }
                  />
                </label>
              );
            })}
          </div>
        )}

        {shownProblem !== null && (
          <div className="banner banner-warning" role="alert">
            <Icon name="warning" />
            <span>{shownProblem}</span>
          </div>
        )}
        {problem !== null && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, problem)}</span>
          </div>
        )}
      </form>

      <footer>
        <button type="submit" form={formId} className="btn btn-primary" disabled={busy}>
          {t("plan.save")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("plan.cancel")}
        </button>
        {props.target.account && planned.length > 0 && (
          <button
            type="button"
            className="btn btn-danger"
            disabled={busy}
            onClick={() =>
              void dispatch([], t("budgets.removed", { account: props.target.account?.path ?? "" }))
            }
          >
            {t("plan.remove")}
          </button>
        )}
      </footer>
    </>
  );
}
