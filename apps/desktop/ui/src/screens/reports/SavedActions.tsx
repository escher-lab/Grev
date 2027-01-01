// Keeping a report by name: saving what a screen shows, saving it again once it has changed,
// saving it as a new report, renaming it, and deleting it. Each is one change, which Undo
// takes back.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import {
  Button,
  Dialog,
  Heading,
  Menu,
  MenuItem,
  MenuTrigger,
  Modal,
  ModalOverlay,
  Popover,
} from "react-aria-components";
import { keys, useEngine, useProblems } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Icon } from "../../components/Icon";
import { EngineError, type SavedDefinition, type SavedReportView } from "../../engine";
import { describeError, useT } from "../../i18n";

/** A value with its keys in order and nothing empty, so that two equal definitions read alike. */
function canonical(value: unknown): unknown {
  if (Array.isArray(value)) {
    return value.map(canonical);
  }
  if (value !== null && typeof value === "object") {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>)
        .filter(([, inner]) => inner !== null && inner !== undefined)
        .sort(([a], [b]) => a.localeCompare(b))
        .map(([key, inner]) => [key, canonical(inner)]),
    );
  }
  return value;
}

/** Whether two definitions show the same. */
export function sameDefinition(a: SavedDefinition, b: SavedDefinition): boolean {
  return JSON.stringify(canonical(a)) === JSON.stringify(canonical(b));
}

/**
 * The saved report a screen's address names, if it still exists, and what is to hear that it is
 * being deleted: from then on it is not asked for again, since the book has it no more.
 */
export function useSavedReport(id: string | undefined) {
  const engine = useEngine();
  const [going, setGoing] = useState<string>();
  if (going !== undefined && going !== id) {
    // The address names it no more. Undo may bring it back.
    setGoing(undefined);
  }
  const { data, error } = useQuery({
    queryKey: keys.savedReport(id ?? ""),
    queryFn: () => engine.savedReport(id ?? ""),
    enabled: id !== undefined && id !== going,
    retry: false,
  });
  const isMissing = error instanceof EngineError && error.code === "report.not_found";
  return {
    saved: isMissing ? undefined : data,
    onDeleting: (deleting: boolean) => setGoing(deleting ? id : undefined),
  };
}

type Naming = { mode: "new" | "copy" | "rename" } | null;

export function SavedActions(props: {
  /** What the screen shows now, as it would be saved. */
  definition: SavedDefinition;
  /** The saved report shown, if it is one. */
  saved: SavedReportView | undefined;
  /** Says what happened, in words. */
  onDone: (message: string) => void;
  /** Shows the report saved, by id, or none once deleted. */
  onSaved: (id: string | undefined) => void;
  /** Hears that the saved report is being deleted, or is to stay after all. */
  onDeleting: (deleting: boolean) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const [naming, setNaming] = useState<Naming>(null);
  const [deleting, setDeleting] = useState(false);
  const saved = props.saved;
  const changed = saved !== undefined && !sameDefinition(saved.definition, props.definition);

  async function saveChanges() {
    if (!saved) {
      return;
    }
    try {
      await engine.dispatch({ type: "editReport", id: saved.id, definition: props.definition });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(t("saved.changed", { name: saved.name }));
    } catch (error) {
      problems.report(error);
    }
  }

  async function remove() {
    setDeleting(false);
    if (!saved) {
      return;
    }
    props.onDeleting(true);
    try {
      await engine.dispatch({ type: "deleteReport", id: saved.id });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onSaved(undefined);
      props.onDone(t("saved.deleted", { name: saved.name }));
    } catch (error) {
      props.onDeleting(false);
      problems.report(error);
    }
  }

  return (
    <>
      {saved === undefined ? (
        <button type="button" className="btn" onClick={() => setNaming({ mode: "new" })}>
          <Icon name="save" />
          {t("saved.save")}
        </button>
      ) : (
        <>
          {changed && (
            <button type="button" className="btn btn-primary" onClick={() => void saveChanges()}>
              <Icon name="save" />
              {t("saved.saveChanges")}
            </button>
          )}
          <MenuTrigger>
            <Button className="btn">
              {t("saved.menu")}
              <Icon name="chevronDown" size={18} />
            </Button>
            <Popover className="menu-popover" placement="bottom end">
              <Menu
                className="menu"
                aria-label={t("saved.menu.label", { name: saved.name })}
                onAction={(action) => {
                  if (action === "delete") {
                    setDeleting(true);
                  } else {
                    setNaming({ mode: action === "copy" ? "copy" : "rename" });
                  }
                }}
              >
                <MenuItem id="copy" className="menu-item">
                  {t("saved.saveAsNew")}
                </MenuItem>
                <MenuItem id="rename" className="menu-item">
                  {t("saved.rename")}
                </MenuItem>
                <MenuItem id="delete" className="menu-item">
                  {t("saved.delete")}
                </MenuItem>
              </Menu>
            </Popover>
          </MenuTrigger>
        </>
      )}
      <NameDrawer
        naming={naming}
        saved={saved}
        definition={props.definition}
        onClose={() => setNaming(null)}
        onDone={(id, message) => {
          props.onSaved(id);
          props.onDone(message);
        }}
      />
      <ConfirmDialog
        isOpen={deleting}
        title={t("saved.confirm.title", { name: saved?.name ?? "" })}
        body={t("saved.confirm.body")}
        confirmLabel={t("saved.delete.confirm")}
        cancelLabel={t("saved.cancel")}
        onConfirm={() => void remove()}
        onCancel={() => setDeleting(false)}
      />
    </>
  );
}

function NameDrawer(props: {
  naming: Naming;
  saved: SavedReportView | undefined;
  definition: SavedDefinition;
  onClose: () => void;
  onDone: (id: string, message: string) => void;
}) {
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={props.naming !== null}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer">
          {props.naming !== null && <NameForm {...props} mode={props.naming.mode} />}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function NameForm(props: {
  mode: "new" | "copy" | "rename";
  saved: SavedReportView | undefined;
  definition: SavedDefinition;
  onClose: () => void;
  onDone: (id: string, message: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const formId = useId();
  const ids = { name: useId(), notes: useId(), hint: useId() };
  const renaming = props.mode === "rename" && props.saved !== undefined;
  const [name, setName] = useState(
    renaming
      ? (props.saved?.name ?? "")
      : props.mode === "copy" && props.saved
        ? t("saved.copyName", { name: props.saved.name })
        : "",
  );
  const [notes, setNotes] = useState(renaming ? (props.saved?.notes ?? "") : "");
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);

  async function save(event: FormEvent) {
    event.preventDefault();
    setProblem(null);
    setBusy(true);
    try {
      if (renaming && props.saved) {
        await engine.dispatch({ type: "editReport", id: props.saved.id, name, notes });
        await queryClient.invalidateQueries({ queryKey: keys.book });
        props.onDone(props.saved.id, t("saved.renamed", { name: name.trim() }));
      } else {
        const outcome = await engine.dispatch({
          type: "saveReport",
          name,
          notes,
          definition: props.definition,
        });
        await queryClient.invalidateQueries({ queryKey: keys.book });
        const id = outcome.result.type === "reportSaved" ? outcome.result.id : undefined;
        if (id !== undefined) {
          props.onDone(id, t("saved.saved", { name: name.trim() }));
        }
      }
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  const title = renaming
    ? t("saved.rename.title")
    : props.mode === "copy"
      ? t("saved.saveAsNew.title")
      : t("saved.save.title");
  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {title}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("saved.close")}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>
      <form id={formId} className="body" onSubmit={save}>
        {problem !== null && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, problem)}</span>
          </div>
        )}
        <div className="field">
          <label htmlFor={ids.name}>{t("saved.name")}</label>
          <input
            type="text"
            id={ids.name}
            value={name}
            aria-describedby={ids.hint}
            // biome-ignore lint/a11y/noAutofocus: the drawer opens to be typed into.
            autoFocus
            onChange={(event) => setName(event.target.value)}
          />
          <span id={ids.hint} className="field-hint">
            {t("saved.name.hint")}
          </span>
        </div>
        <div className="field">
          <label htmlFor={ids.notes}>{t("saved.notes")}</label>
          <textarea
            id={ids.notes}
            rows={3}
            value={notes}
            onChange={(event) => setNotes(event.target.value)}
          />
        </div>
      </form>
      <footer>
        <button type="submit" form={formId} className="btn btn-primary" disabled={busy}>
          {renaming ? t("saved.rename.save") : t("saved.save.confirm")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("saved.cancel")}
        </button>
      </footer>
    </>
  );
}
