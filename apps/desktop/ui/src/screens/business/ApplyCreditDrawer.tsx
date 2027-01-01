// Applying a credit: setting a credit of a contact's, a credit note or money paid on account,
// against what is open with them in the same account. No money moves. What it settles is
// proposed oldest due first, as far as the credit goes, and each share can be changed.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import type { CommodityView, ContactPageView, ContactSummary, OpenItemView } from "../../engine";
import { readerLocale } from "../../format/amount";
import { canonical, evaluateFigure, formatDate, numberMarks, toMinor } from "../../format/entry";
import { useT } from "../../i18n";
import { amountWords, itemName, itemNameAlone } from "./openItems";
import { DrawerHead, ProblemNote, SideDrawer } from "./parts";

export function ApplyCreditDrawer(props: {
  /** The contact's page it opens over, or null while it is closed. */
  page: ContactPageView | null;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  return (
    <SideDrawer isOpen={props.page !== null} onClose={props.onClose} widest>
      {props.page && (
        <ApplyForm
          contact={props.page.contact}
          currency={props.page.currency}
          onClose={props.onClose}
          onDone={props.onDone}
        />
      )}
    </SideDrawer>
  );
}

/** An item's place in the book: its transaction in its account. */
function keyOf(item: OpenItemView): string {
  return `${item.transaction}|${item.account.id}`;
}

/** What is open on an item, as a positive whole number of smallest units. */
function openOf(item: OpenItemView): bigint {
  const minor = toMinor(item.open, item.currency.scale) ?? 0n;
  return minor < 0n ? -minor : minor;
}

/** Shares for a credit: the oldest due first, each as much as is open, as far as it goes. */
function proposed(credit: bigint, targets: readonly OpenItemView[]): Map<string, bigint> {
  const shares = new Map<string, bigint>();
  let left = credit;
  for (const target of targets) {
    if (left <= 0n) {
      break;
    }
    // Bigints have no Math.min: the smaller of the two, by hand.
    let share = left;
    const open = openOf(target);
    if (open < share) {
      share = open;
    }
    shares.set(keyOf(target), share);
    left -= share;
  }
  return shares;
}

function ApplyForm(props: {
  contact: ContactSummary;
  /** What the page's figures are in: an amount in any other currency says which. */
  currency: CommodityView;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const formId = useId();
  const fromId = useId();
  const { contact } = props;
  const items = useQuery({
    queryKey: keys.openItems(contact.id, ""),
    queryFn: () => engine.openItems({ contact: contact.id, settled: false }),
  });
  const [chosen, setChosen] = useState<string | null>(null);
  const [shares, setShares] = useState<Record<string, string> | null>(null);
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);

  const all = items.data?.items ?? [];
  const credits = all.filter((item) => item.open.startsWith("-"));
  const credit = credits.find((item) => keyOf(item) === chosen) ?? credits[0];
  const targets = credit
    ? all
        .filter(
          (item) =>
            item.account.id === credit.account.id &&
            !item.open.startsWith("-") &&
            openOf(item) > 0n,
        )
        .sort(
          (a, b) =>
            (a.dueDate ?? a.date).localeCompare(b.dueDate ?? b.date) ||
            a.date.localeCompare(b.date),
        )
    : [];
  const scale = credit?.currency.scale ?? 2;
  const decimal = numberMarks(locale).decimal;
  const asTyped = (minor: bigint) => canonical(minor, scale).replace(".", decimal);
  const proposal: Record<string, string> = Object.fromEntries(
    [...proposed(credit ? openOf(credit) : 0n, targets)].map(([key, minor]) => [
      key,
      asTyped(minor),
    ]),
  );
  const current = shares ?? proposal;

  /** A share as typed, in smallest units: nought for none, null where it cannot be. */
  function shareOf(target: OpenItemView): bigint | null {
    const text = current[keyOf(target)] ?? "";
    if (text.trim() === "") {
      return 0n;
    }
    const read = evaluateFigure(text, scale, locale);
    const minor = read === null ? null : toMinor(read, scale);
    return minor === null || minor < 0n || minor > openOf(target) ? null : minor;
  }

  let total = 0n;
  let valid = true;
  for (const target of targets) {
    const minor = shareOf(target);
    if (minor === null) {
      valid = false;
    } else {
      total += minor;
    }
  }
  const left = credit ? openOf(credit) - total : 0n;
  const ready = credit !== undefined && valid && total > 0n && left >= 0n;

  async function apply(event: FormEvent) {
    event.preventDefault();
    if (!ready || !credit) {
      return;
    }
    const to = targets.flatMap((target) => {
      const minor = shareOf(target);
      return minor === null || minor === 0n
        ? []
        : [{ item: target.transaction, amount: canonical(minor, scale), discount: "" }];
    });
    setProblem(null);
    setBusy(true);
    try {
      await engine.dispatch({
        type: "allocate",
        from: credit.transaction,
        account: credit.account.id,
        to,
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(t("applyCredit.done", { name: contact.name }));
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  const money = (amount: string, currency: CommodityView) =>
    amountWords(amount, currency, props.currency, locale);

  return (
    <>
      <DrawerHead title={t("applyCredit.title")} onClose={props.onClose} />
      <form id={formId} className="body" onSubmit={apply}>
        <p>{t("applyCredit.intro", { name: contact.name })}</p>
        {items.isError && <ProblemNote problem={items.error} />}
        {items.data && !credit && (
          <div className="banner" role="status">
            <Icon name="checkCircle" />
            <span>{t("applyCredit.none", { name: contact.name })}</span>
          </div>
        )}
        {credit && (
          <>
            <div className="field">
              <label htmlFor={fromId}>{t("applyCredit.from")}</label>
              <select
                id={fromId}
                // biome-ignore lint/a11y/noAutofocus: the drawer was opened to choose this.
                autoFocus
                value={keyOf(credit)}
                onChange={(event) => {
                  setChosen(event.target.value);
                  setShares(null);
                }}
              >
                {credits.map((item) => (
                  <option key={keyOf(item)} value={keyOf(item)}>
                    {t("applyCredit.from.option", {
                      item: itemName(t, item),
                      date: formatDate(item.date, locale),
                      open: money(item.open.replace("-", ""), item.currency),
                    })}
                  </option>
                ))}
              </select>
            </div>
            <section aria-labelledby={`${formId}-items`}>
              <h3 id={`${formId}-items`}>{t("applyCredit.items")}</h3>
              {targets.length === 0 ? (
                <p className="muted">{t("applyCredit.nothingOpen", { name: contact.name })}</p>
              ) : (
                <TableScroll>
                  <table className="table payment-items-table">
                    <caption className="sr-only">{t("applyCredit.items")}</caption>
                    <thead>
                      <tr>
                        <th scope="col">{t("paymentDrawer.column.item")}</th>
                        <th scope="col">{t("paymentDrawer.column.due")}</th>
                        <th scope="col" className="num" id={`${formId}-open`}>
                          {t("paymentDrawer.column.open")}
                        </th>
                        <th scope="col" className="num">
                          {t("paymentDrawer.column.share")}
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {targets.map((target) => {
                        const key = keyOf(target);
                        return (
                          <tr key={key}>
                            <td>
                              <span className="item-name">{itemName(t, target)}</span>
                              <span className="muted"> · {formatDate(target.date, locale)}</span>
                            </td>
                            <td className="invoice-date">
                              {target.dueDate ? formatDate(target.dueDate, locale) : ""}
                            </td>
                            <td className="num" id={`${formId}-${key}`}>
                              <Figure
                                amount={target.open}
                                commodity={target.currency}
                                showCode={target.currency.id !== props.currency.id}
                              />
                            </td>
                            <td className="num">
                              <input
                                type="text"
                                inputMode="decimal"
                                autoComplete="off"
                                spellCheck={false}
                                className="num share-input"
                                aria-label={t("paymentDrawer.share", {
                                  number: itemNameAlone(t, target, locale),
                                })}
                                aria-describedby={`${formId}-open ${formId}-${key}`}
                                aria-invalid={shareOf(target) === null || undefined}
                                value={current[key] ?? ""}
                                onChange={(event) =>
                                  setShares({ ...current, [key]: event.target.value })
                                }
                              />
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </TableScroll>
              )}
              {targets.length > 0 && (
                <dl className="payment-summary">
                  <dt className="total">{t("applyCredit.left")}</dt>
                  <dd className="num total">
                    <Figure
                      amount={canonical(left < 0n ? 0n : left, scale)}
                      commodity={credit.currency}
                      withSymbol
                    />
                  </dd>
                </dl>
              )}
              {left < 0n && (
                <div className="banner banner-warning" role="status">
                  <Icon name="warning" />
                  <span>
                    {t("applyCredit.over", {
                      amount: money(canonical(-left, scale), credit.currency),
                    })}
                  </span>
                </div>
              )}
            </section>
          </>
        )}
        <ProblemNote problem={problem} />
      </form>
      <footer>
        <button type="submit" form={formId} className="btn btn-primary" disabled={busy || !ready}>
          <Icon name="link" />
          {t("applyCredit.save")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("business.cancel")}
        </button>
      </footer>
    </>
  );
}
