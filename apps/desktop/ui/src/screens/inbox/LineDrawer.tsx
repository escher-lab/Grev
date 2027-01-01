// One line in full: everything the bank says about it, what the inbox proposes and why,
// the transactions in the book it could be, and the earlier ones it was learned from.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine, useProblems } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { useScrollStop } from "../../components/useScrollStop";
import type { AccountProposal, Command, Proposal } from "../../engine";
import { formatAmount, formatMoment, readerLocale } from "../../format/amount";
import { formatDate, listOf } from "../../format/entry";
import { describeError, describeItem, type Translate, useT } from "../../i18n";
import { useBusiness } from "../business/BusinessHead";
import type { PaymentStart } from "../business/PaymentDrawer";
import { conditionFor } from "./data";
import { LevelStatus } from "./proposal";
import type { RuleDraft } from "./RuleDrawer";

export function LineDrawer(props: {
  id: string | null;
  onClose: () => void;
  onMakeRule: (draft: RuleDraft) => void;
  onAnnounce: (text: string) => void;
  /** Opens the payment drawer for the line, where the book keeps a business. */
  onRecordPayment?: (start: PaymentStart) => void;
}) {
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={props.id !== null}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer drawer-wide">
          {props.id !== null && <LineDetails {...props} id={props.id} />}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function LineDetails(props: {
  id: string;
  onClose: () => void;
  onMakeRule: (draft: RuleDraft) => void;
  onAnnounce: (text: string) => void;
  onRecordPayment?: (start: PaymentStart) => void;
}) {
  const engine = useEngine();
  const business = useBusiness();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const locale = readerLocale();
  const line = useQuery({
    queryKey: keys.inboxLine(props.id),
    queryFn: () => engine.inboxLine(props.id),
  });

  async function act(command: Command, words: string) {
    try {
      await engine.dispatch(command);
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onAnnounce(words);
      props.onClose();
    } catch (error) {
      problems.report(error);
      props.onClose();
    }
  }

  const view = line.data;
  const row = view?.row;
  const title = row ? row.payee || row.memo : "";
  const waiting = row?.state === "waiting";
  const scrollStop = useScrollStop(title);

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {title}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("line.close")}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>

      <div className="body" {...scrollStop}>
        {line.isError && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, line.error)}</span>
          </div>
        )}
        {view && row && (
          <>
            <section className="history-section" aria-labelledby="line-bank">
              <h3 id="line-bank">{t("line.bank")}</h3>
              <dl className="details">
                <dt>{t("line.date")}</dt>
                <dd>{formatDate(row.date, locale)}</dd>
                <dt>{t("line.amount")}</dt>
                <dd>
                  <Figure amount={row.amount} commodity={row.account.commodity} withSymbol />
                </dd>
                {row.payee && (
                  <>
                    <dt>{t("line.payee")}</dt>
                    <dd>{row.payee}</dd>
                  </>
                )}
                {row.memo && (
                  <>
                    <dt>{t("line.memo")}</dt>
                    <dd>{row.memo}</dd>
                  </>
                )}
                {row.number && (
                  <>
                    <dt>{t("line.number")}</dt>
                    <dd>{row.number}</dd>
                  </>
                )}
                {view.kind && (
                  <>
                    <dt>{t("line.kind")}</dt>
                    <dd>{view.kind}</dd>
                  </>
                )}
                {view.valueDate && (
                  <>
                    <dt>{t("line.valueDate")}</dt>
                    <dd>{formatDate(view.valueDate, locale)}</dd>
                  </>
                )}
                {view.bankId && (
                  <>
                    <dt>{t("line.bankId")}</dt>
                    <dd className="line-reference">{view.bankId}</dd>
                  </>
                )}
                {view.hint && (
                  <>
                    <dt>{t("line.hint")}</dt>
                    <dd>{view.hint}</dd>
                  </>
                )}
                <dt>{t("line.statement")}</dt>
                <dd>{view.fileName}</dd>
                <dt>{t("line.imported")}</dt>
                <dd>{formatMoment(view.importedAt, locale)}</dd>
              </dl>
            </section>

            <section className="history-section" aria-labelledby="line-proposal">
              <h3 id="line-proposal">{t("line.proposal")}</h3>
              {waiting ? (
                <>
                  <p>
                    <LevelStatus level={row.level} t={t} />
                  </p>
                  <p>{why(t, row.proposal, locale)}</p>
                  {view.account && row.proposal.type !== "account" && (
                    <p className="muted">
                      {t("line.otherwise", { account: view.account.account.path })}
                    </p>
                  )}
                </>
              ) : (
                <p>{t(`line.state.${row.state}` as const)}</p>
              )}
            </section>

            {waiting && view.candidates.length > 0 && (
              <section className="history-section" aria-labelledby="line-candidates">
                <h3 id="line-candidates">{t("line.candidates")}</h3>
                <ul className="history-list">
                  {view.candidates.map((candidate) => (
                    <li key={candidate.transactionId} className="line-candidate">
                      <span>
                        {t("line.candidate", {
                          date: formatDate(candidate.date, locale),
                          description: candidate.description,
                          confidence: candidate.confidence,
                        })}
                      </span>
                      <button
                        type="button"
                        className="btn"
                        onClick={() =>
                          void act(
                            {
                              type: "matchLine",
                              line: row.lineId,
                              transaction: candidate.transactionId,
                            },
                            t("action.inbox.match", { detail: candidate.description }),
                          )
                        }
                      >
                        <Icon name="link" />
                        {t("line.matchThis")}
                      </button>
                    </li>
                  ))}
                </ul>
              </section>
            )}

            {view.examples.length > 0 && (
              <section className="history-section" aria-labelledby="line-examples">
                <h3 id="line-examples">{t("line.examples")}</h3>
                <ul className="import-notes">
                  {view.examples.map((example) => (
                    <li key={`${example.description}-${example.date}`}>
                      <span>
                        {t("line.example", {
                          description: example.description,
                          count: example.count,
                          date: formatDate(example.date, locale),
                        })}
                      </span>
                      <span className="muted">{example.account.path}</span>
                    </li>
                  ))}
                </ul>
              </section>
            )}
          </>
        )}
      </div>

      {view && row && (
        <footer className="line-drawer-actions">
          {waiting ? (
            <>
              <button
                type="button"
                className="btn btn-primary"
                disabled={row.level === "choose" && row.proposal.type === "nothing"}
                onClick={() =>
                  void act(
                    { type: "enterLines", lines: [row.lineId], ready: false },
                    t("inbox.entered", { count: 1 }),
                  )
                }
              >
                {t("line.enter")}
              </button>
              <button
                type="button"
                className="btn"
                onClick={() =>
                  void act(
                    { type: "dismissLines", lines: [row.lineId] },
                    t("inbox.dismissedCount", { count: 1 }),
                  )
                }
              >
                {t("line.dismiss")}
              </button>
              <button
                type="button"
                className="btn"
                onClick={() =>
                  props.onMakeRule({
                    condition: conditionFor(row.payee || row.memo),
                    fromAccount: row.account.id,
                    account: ruleAccount(row.proposal, view.account),
                  })
                }
              >
                <Icon name="rule" />
                {t("line.makeRule")}
              </button>
              {business.data?.setUp && props.onRecordPayment && (
                <button
                  type="button"
                  className="btn"
                  onClick={() =>
                    props.onRecordPayment?.(
                      row.proposal.type === "payment"
                        ? {
                            line: row.lineId,
                            contact: row.proposal.contact,
                            kind: row.proposal.kind,
                            items: row.proposal.items.map((item) => item.transaction),
                            owedAccount: row.proposal.account.id,
                          }
                        : {
                            line: row.lineId,
                            kind: row.amount.startsWith("-") ? "paid" : "received",
                          },
                    )
                  }
                >
                  <Icon name="payment" />
                  {t("line.recordPayment")}
                </button>
              )}
            </>
          ) : row.state === "dismissed" ? (
            <button
              type="button"
              className="btn btn-primary"
              onClick={() =>
                void act(
                  { type: "restoreLines", lines: [row.lineId] },
                  t("inbox.restoredCount", { count: 1 }),
                )
              }
            >
              {t("line.restore")}
            </button>
          ) : null}
          <button type="button" className="btn btn-ghost" onClick={props.onClose}>
            {t("line.close")}
          </button>
        </footer>
      )}
    </>
  );
}

/** The account a rule made from a line would file it under, where one is proposed. */
function ruleAccount(proposal: Proposal, fallback: AccountProposal | null): string {
  if (proposal.type === "account") {
    return proposal.account.id;
  }
  return fallback?.account.id ?? "";
}

/** Why the inbox proposes what it does, in a sentence. */
function why(t: Translate, proposal: Proposal, locale: string): string {
  switch (proposal.type) {
    case "account": {
      const account = proposal.account.path;
      switch (proposal.source) {
        case "rule":
          return t("line.why.rule", { rule: proposal.rule ?? "", account });
        case "learned":
          return t("line.why.learned", {
            count: proposal.examples,
            account,
            confidence: proposal.confidence,
          });
        case "chosen":
          return t("line.why.chosen", { account });
        case "statement":
          return t("line.why.statement", { account, confidence: proposal.confidence });
      }
      return account;
    }
    case "match":
      return t("line.why.match", {
        description: proposal.description,
        date: formatDate(proposal.date, locale),
        confidence: proposal.confidence,
      });
    case "transfer":
      return t("line.why.transfer", {
        account: proposal.account.path,
        date: formatDate(proposal.date, locale),
        confidence: proposal.confidence,
      });
    case "duplicate":
      return t("line.why.duplicate", { file: proposal.fileName });
    case "payment": {
      const commodity = proposal.account.commodity;
      const money = (amount: string) => formatAmount(amount, commodity, { locale }).text;
      const sentences = [
        t(proposal.confidence >= 75 ? "line.why.payment.ready" : "line.why.payment.check", {
          contact: proposal.contactName,
          confidence: proposal.confidence,
        }),
      ];
      if (proposal.items.length > 0) {
        sentences.push(
          t("line.why.payment.settles", {
            items: listOf(
              proposal.items.map((item) =>
                t("line.why.payment.item", {
                  item: describeItem(t, item, locale),
                  amount: money(item.amount),
                }),
              ),
              locale,
            ),
          }),
        );
      }
      if (!/^-?0*\.?0*$/.test(proposal.onAccount)) {
        sentences.push(t("line.why.payment.onAccount", { amount: money(proposal.onAccount) }));
      }
      return sentences.join(" ");
    }
    case "nothing":
      return t("line.why.nothing");
  }
}
