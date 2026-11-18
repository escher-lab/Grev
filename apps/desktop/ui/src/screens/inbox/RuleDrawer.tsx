// Making or changing a rule: the words a line must have, the account it must come from if
// any, and where to file it. As the words are typed, the drawer says how many waiting lines
// and earlier transactions they match, so a rule can be tried before it is saved.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Icon } from "../../components/Icon";
import type { AccountView, RuleInput } from "../../engine";
import { describeError, useT } from "../../i18n";
import { useDebounced } from "../register/data";

/** A rule as the drawer starts with it: one to change, or the makings of a new one. */
export interface RuleDraft {
  /** The rule being changed; absent for a new one. */
  id?: string;
  name?: string;
  condition: string;
  /** An account id, or empty for any account. */
  fromAccount: string;
  /** An account id, or empty until one is chosen. */
  account: string;
  description?: string;
  enabled?: boolean;
}

export function RuleDrawer(props: {
  draft: RuleDraft | null;
  onClose: () => void;
  onSaved: (text: string) => void;
}) {
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={props.draft !== null}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer">
          {props.draft && (
            <RuleForm
              // A fresh form for each rule opened.
              key={props.draft.id ?? `new-${props.draft.condition}`}
              draft={props.draft}
              onClose={props.onClose}
              onSaved={props.onSaved}
            />
          )}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function RuleForm(props: {
  draft: RuleDraft;
  onClose: () => void;
  onSaved: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const formId = useId();
  const nameId = useId();
  const conditionId = useId();
  const fromId = useId();
  const accountId = useId();
  const descriptionId = useId();

  const [name, setName] = useState(props.draft.name ?? "");
  const [condition, setCondition] = useState(props.draft.condition);
  const [from, setFrom] = useState(props.draft.fromAccount);
  const [account, setAccount] = useState(props.draft.account);
  const [description, setDescription] = useState(props.draft.description ?? "");
  const [enabled, setEnabled] = useState(props.draft.enabled ?? true);
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);

  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  const postable: AccountView[] = (accounts.data?.accounts ?? []).filter(
    (candidate) => !candidate.placeholder && !candidate.hidden,
  );
  const banks = postable.filter(
    (candidate) => candidate.kind === "asset" || candidate.kind === "liability",
  );

  const tried = useDebounced(condition.trim(), 300);
  const test = useQuery({
    queryKey: keys.testRule(tried, from),
    queryFn: () => engine.testRule({ condition: tried, ...(from ? { fromAccount: from } : {}) }),
    enabled: tried !== "",
  });

  async function save(event: FormEvent) {
    event.preventDefault();
    const rule: RuleInput = {
      name: name.trim(),
      condition: condition.trim(),
      account,
      enabled,
      ...(from ? { fromAccount: from } : {}),
      ...(description.trim() ? { description: description.trim() } : {}),
    };
    setBusy(true);
    try {
      await engine.dispatch(
        props.draft.id
          ? { type: "editRule", id: props.draft.id, rule }
          : { type: "createRule", ...rule },
      );
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onSaved(t("rule.saved", { rule: rule.name || rule.condition }));
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  async function remove() {
    if (!props.draft.id) {
      return;
    }
    setConfirming(false);
    try {
      await engine.dispatch({ type: "deleteRule", id: props.draft.id });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onClose();
    } catch (error) {
      setProblem(error);
    }
  }

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {t(props.draft.id ? "rule.title.edit" : "rule.title.new")}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("rule.close")}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>

      <form id={formId} className="body" onSubmit={save}>
        <div className="field">
          <label htmlFor={conditionId}>{t("rule.condition")}</label>
          <input
            id={conditionId}
            type="text"
            required
            // biome-ignore lint/a11y/noAutofocus: the drawer was opened to write this.
            autoFocus
            value={condition}
            aria-describedby={`${conditionId}-hint ${conditionId}-test`}
            onChange={(event) => setCondition(event.target.value)}
          />
          <span id={`${conditionId}-hint`} className="field-hint">
            {t("rule.condition.hint")}
          </span>
          <span id={`${conditionId}-test`} className="field-hint" role="status">
            {test.data &&
              tried !== "" &&
              (test.data.ignored.length > 0 ? (
                <span className="status status-warning">
                  <Icon name="warning" size={18} />
                  {t("rule.test.ignored", { terms: test.data.ignored.join(", ") })}
                </span>
              ) : (
                <>
                  {t("rule.test", { waiting: test.data.waiting, earlier: test.data.earlier })}
                  {test.data.examples.length > 0 &&
                    ` ${t("rule.test.examples", { examples: test.data.examples.join(", ") })}`}
                </>
              ))}
          </span>
        </div>

        <div className="field">
          <label htmlFor={fromId}>{t("rule.from")}</label>
          <select id={fromId} value={from} onChange={(event) => setFrom(event.target.value)}>
            <option value="">{t("rule.from.any")}</option>
            {banks.map((candidate) => (
              <option key={candidate.id} value={candidate.id}>
                {candidate.path}
              </option>
            ))}
          </select>
        </div>

        <div className="field">
          <label htmlFor={accountId}>{t("rule.account")}</label>
          <select
            id={accountId}
            required
            value={account}
            onChange={(event) => setAccount(event.target.value)}
          >
            <option value="" disabled>
              {t("rule.account.none")}
            </option>
            {postable.map((candidate) => (
              <option key={candidate.id} value={candidate.id}>
                {candidate.path}
              </option>
            ))}
          </select>
        </div>

        <div className="field">
          <label htmlFor={descriptionId}>{t("rule.description")}</label>
          <input
            id={descriptionId}
            type="text"
            value={description}
            aria-describedby={`${descriptionId}-hint`}
            onChange={(event) => setDescription(event.target.value)}
          />
          <span id={`${descriptionId}-hint`} className="field-hint">
            {t("rule.description.hint")}
          </span>
        </div>

        <div className="field">
          <label htmlFor={nameId}>{t("rule.name")}</label>
          <input
            id={nameId}
            type="text"
            value={name}
            aria-describedby={`${nameId}-hint`}
            onChange={(event) => setName(event.target.value)}
          />
          <span id={`${nameId}-hint`} className="field-hint">
            {t("rule.name.hint")}
          </span>
        </div>

        <label className="check">
          <input
            type="checkbox"
            checked={enabled}
            onChange={(event) => setEnabled(event.target.checked)}
          />
          <span>{t("rule.enabled")}</span>
        </label>

        {problem !== null && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, problem)}</span>
          </div>
        )}
      </form>

      <footer>
        <button
          type="submit"
          form={formId}
          className="btn btn-primary"
          disabled={busy || account === "" || condition.trim() === ""}
        >
          {t("rule.save")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("rule.cancel")}
        </button>
        {props.draft.id && (
          <button type="button" className="btn btn-danger" onClick={() => setConfirming(true)}>
            {t("rule.delete")}
          </button>
        )}
      </footer>
      <ConfirmDialog
        isOpen={confirming}
        title={t("rule.confirm.title")}
        body={t("rule.confirm.body")}
        confirmLabel={t("rule.delete")}
        cancelLabel={t("rule.cancel")}
        onConfirm={() => void remove()}
        onCancel={() => setConfirming(false)}
      />
    </>
  );
}
