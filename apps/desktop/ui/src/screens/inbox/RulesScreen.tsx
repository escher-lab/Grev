// The rules, in the order they are tried: what each looks for, where it files a line, and
// how many waiting lines it matches now. A rule moves up or down by its buttons, or by Alt
// with an arrow while one of its buttons has focus; it is changed in a drawer.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { keys, ProblemBanner, useEngine, useProblems } from "../../app/context";
import { Icon } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import { WithPath } from "../../components/Words";
import type { RuleView } from "../../engine";
import { describeError, useT } from "../../i18n";
import { ImportDrawer } from "./ImportDrawer";
import { InboxHead, useAnnouncement } from "./InboxFrame";
import { type RuleDraft, RuleDrawer } from "./RuleDrawer";

type Control = "up" | "down" | "edit";

export function RulesScreen() {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const rules = useQuery({ queryKey: keys.rules, queryFn: () => engine.rules() });
  const [importing, setImporting] = useState(false);
  const [draft, setDraft] = useState<RuleDraft | null>(null);
  const [announcement, announce] = useAnnouncement();
  const [busy, setBusy] = useState(false);
  // The button to give focus to once the list shows a rule in its new place.
  const [refocus, setRefocus] = useState<{ id: string; control: Control } | null>(null);
  const controls = useRef(new Map<string, HTMLButtonElement>());

  const list = rules.data?.rules ?? [];

  useEffect(() => {
    if (!refocus || !rules.data) {
      return;
    }
    const wanted = controls.current.get(`${refocus.id}:${refocus.control}`);
    // At the top or the bottom, the button that moved it there can go no further.
    const other = controls.current.get(`${refocus.id}:${refocus.control === "up" ? "down" : "up"}`);
    const target = wanted && !wanted.disabled ? wanted : other;
    target?.focus();
    setRefocus(null);
  }, [refocus, rules.data]);

  async function move(rule: RuleView, by: number, control: Control) {
    const position = rule.position + by;
    if (busy || position < 0 || position >= list.length) {
      return;
    }
    setBusy(true);
    try {
      await engine.dispatch({ type: "moveRule", id: rule.id, position });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      setRefocus({ id: rule.id, control });
      announce(t("rules.moved", { rule: nameOf(rule), position: position + 1 }));
    } catch (error) {
      problems.report(error);
    } finally {
      setBusy(false);
    }
  }

  function onKeyDown(event: KeyboardEvent<HTMLButtonElement>, rule: RuleView, control: Control) {
    if (!event.altKey || (event.key !== "ArrowUp" && event.key !== "ArrowDown")) {
      return;
    }
    event.preventDefault();
    const up = event.key === "ArrowUp";
    void move(rule, up ? -1 : 1, control === "edit" ? "edit" : up ? "up" : "down");
  }

  const register = (rule: RuleView, control: Control) => (element: HTMLButtonElement | null) => {
    const key = `${rule.id}:${control}`;
    if (element) {
      controls.current.set(key, element);
    } else {
      controls.current.delete(key);
    }
  };

  const newRule = () => setDraft({ condition: "", fromAccount: "", account: "" });

  return (
    <main className="main">
      <div className="page inbox-page">
        <ProblemBanner />
        <InboxHead
          onImport={() => setImporting(true)}
          actions={
            list.length > 0 && (
              <button type="button" className="btn btn-primary" onClick={newRule}>
                <Icon name="plus" />
                {t("rules.new")}
              </button>
            )
          }
        />
        <p className="register-note" role="status">
          {announcement}
        </p>

        {rules.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, rules.error)}</span>
          </div>
        ) : rules.isPending ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : list.length === 0 ? (
          <div className="card pattern-blocks">
            <div className="empty">
              <h2>{t("rules.empty.title")}</h2>
              <p>{t("rules.empty.body")}</p>
              <button type="button" className="btn btn-primary" onClick={newRule}>
                <Icon name="plus" />
                {t("rules.new")}
              </button>
            </div>
          </div>
        ) : (
          <>
            <p>{t("rules.intro")}</p>
            <p className="muted">{t("rules.keys")}</p>
            <TableScroll>
              <table className="table rules-table">
                <caption className="sr-only">{t("rules.caption")}</caption>
                <thead>
                  <tr>
                    <th scope="col" className="num">
                      {t("rules.column.order")}
                    </th>
                    <th scope="col">{t("rules.column.when")}</th>
                    <th scope="col">{t("rules.column.from")}</th>
                    <th scope="col">{t("rules.column.account")}</th>
                    <th scope="col">{t("rules.column.description")}</th>
                    <th scope="col" className="num">
                      {t("rules.column.waiting")}
                    </th>
                    <th scope="col">{t("rules.column.state")}</th>
                    <th scope="col">
                      <span className="sr-only">{t("rules.column.actions")}</span>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {list.map((rule, index) => (
                    <tr key={rule.id} className="table-row-h">
                      <td className="num">{rule.position + 1}</td>
                      <td>
                        {rule.name && <span className="rule-name">{rule.name}</span>}
                        <code className="rule-condition">{rule.condition}</code>
                      </td>
                      <td className="col-words">
                        {rule.fromAccount ? (
                          <WithPath text={rule.fromAccount.path} />
                        ) : (
                          t("rules.anyAccount")
                        )}
                      </td>
                      <td className="col-words">
                        <WithPath text={rule.account.path} />
                      </td>
                      <td className="col-words">
                        {rule.description ?? (
                          <span className="muted">{t("rules.bankWording")}</span>
                        )}
                      </td>
                      <td className="num">{rule.waiting}</td>
                      <td>
                        {rule.enabled ? (
                          <span className="status status-positive">
                            <Icon name="checkCircle" size={18} />
                            {t("rules.enabled")}
                          </span>
                        ) : (
                          <span className="status">
                            <Icon name="pause" size={18} />
                            {t("rules.disabled")}
                          </span>
                        )}
                      </td>
                      <td>
                        <div className="row-actions">
                          <button
                            ref={register(rule, "up")}
                            type="button"
                            className="btn btn-icon"
                            aria-label={t("rules.moveUp", { rule: nameOf(rule) })}
                            title={t("rules.moveUp", { rule: nameOf(rule) })}
                            disabled={index === 0}
                            onClick={() => void move(rule, -1, "up")}
                            onKeyDown={(event) => onKeyDown(event, rule, "up")}
                          >
                            <Icon name="arrowUp" />
                          </button>
                          <button
                            ref={register(rule, "down")}
                            type="button"
                            className="btn btn-icon"
                            aria-label={t("rules.moveDown", { rule: nameOf(rule) })}
                            title={t("rules.moveDown", { rule: nameOf(rule) })}
                            disabled={index === list.length - 1}
                            onClick={() => void move(rule, 1, "down")}
                            onKeyDown={(event) => onKeyDown(event, rule, "down")}
                          >
                            <Icon name="arrowDown" />
                          </button>
                          <button
                            ref={register(rule, "edit")}
                            type="button"
                            className="btn btn-icon"
                            aria-label={t("rules.edit", { rule: nameOf(rule) })}
                            title={t("rules.edit", { rule: nameOf(rule) })}
                            onClick={() =>
                              setDraft({
                                id: rule.id,
                                name: rule.name,
                                condition: rule.condition,
                                fromAccount: rule.fromAccount?.id ?? "",
                                account: rule.account.id,
                                description: rule.description ?? "",
                                enabled: rule.enabled,
                              })
                            }
                            onKeyDown={(event) => onKeyDown(event, rule, "edit")}
                          >
                            <Icon name="edit" />
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </TableScroll>
          </>
        )}
      </div>

      <RuleDrawer draft={draft} onClose={() => setDraft(null)} onSaved={announce} />
      <ImportDrawer
        isOpen={importing}
        account=""
        onClose={() => setImporting(false)}
        onImported={(text) => {
          setImporting(false);
          announce(text);
        }}
      />
    </main>
  );
}

function nameOf(rule: RuleView): string {
  return rule.name || rule.condition;
}
