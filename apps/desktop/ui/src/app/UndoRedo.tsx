// Undo and redo, on the ink bar and on the keyboard.
//
// Both are ordinary commands to the engine. Every action is recorded as a change set
// that holds what each row was before and after, so anything can be reversed, and the
// reversal is itself recorded. Undoing an action that recorded something going out, such as
// a document marked as sent, asks first: its number has been seen.

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useEffect, useId, useRef, useState } from "react";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { Icon } from "../components/Icon";
import { oneAtATime } from "../components/oneAtATime";
import { toEngineError, type UndoState } from "../engine";
import { describeAction, useT } from "../i18n";
import { keys, useEngine, useProblems } from "./context";

type Direction = "undo" | "redo";
type Reversal = Direction | "undoConfirmed";

export function UndoRedo({ state }: { state: UndoState | null }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const [announcement, setAnnouncement] = useState("");
  const [asking, setAsking] = useState(false);
  const undoHint = useId();
  const redoHint = useId();

  const run = useMutation({
    mutationFn: (direction: Reversal) => engine.dispatch({ type: direction }),
    onSuccess: (outcome) => {
      if (outcome.result.type === "undone") {
        setAnnouncement(t("undo.done", { action: describeAction(t, outcome.result) }));
      } else if (outcome.result.type === "redone") {
        setAnnouncement(t("redo.done", { action: describeAction(t, outcome.result) }));
      }
      // The engine also announces the change to every window. Asking again here as
      // well means this window never waits on that announcement.
      void queryClient.invalidateQueries({ queryKey: keys.book });
    },
    onError: (error) => {
      // The engine asks too, should this window not yet know that the action went out.
      if (toEngineError(error).code === "undo.sent") {
        setAsking(true);
        void queryClient.invalidateQueries({ queryKey: keys.book });
        return;
      }
      problems.report(error);
    },
  });

  const undo = state?.undo ?? null;
  const redo = state?.redo ?? null;
  const busy = run.isPending;
  /** Reverses, or for an action that went out, asks first. */
  const request = (direction: Direction) => {
    if (direction === "undo" && undo?.asks) {
      setAsking(true);
    } else {
      run.mutate(direction);
    }
  };

  // The keyboard handler is attached once and reads the latest state through this.
  const latest = useRef({ undo, redo, busy, request });
  latest.current = { undo, redo, busy, request };

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (!(event.ctrlKey || event.metaKey) || event.altKey) {
        return;
      }
      const key = event.key.toLowerCase();
      const direction: Direction | null =
        key === "z" && !event.shiftKey ? "undo" : key === "y" || key === "z" ? "redo" : null;
      // In a text field these keys undo typing, as they do in every other program.
      if (direction === null || isEditingText(event.target)) {
        return;
      }
      event.preventDefault();
      const now = latest.current;
      if (!now.busy && now[direction] !== null) {
        now.request(direction);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  return (
    <div className="topbar-actions">
      {/* With nothing to reverse they do nothing, but can still have the focus: whoever undoes the
          first of all changes stays where they are, and hears that nothing is left. */}
      <button
        type="button"
        className="bar-button"
        aria-describedby={undoHint}
        {...oneAtATime(undo === null || busy, () => request("undo"))}
      >
        <Icon name="undo" />
        {t("undo.label")}
      </button>
      <button
        type="button"
        className="bar-button"
        aria-describedby={redoHint}
        {...oneAtATime(redo === null || busy, () => request("redo"))}
      >
        <Icon name="redo" />
        {t("redo.label")}
      </button>
      {/* What each button would reverse, for a screen reader to say with the button. */}
      <span id={undoHint} className="sr-only">
        {undo ? t("undo.describe", { action: describeAction(t, undo) }) : t("undo.nothing")}
      </span>
      <span id={redoHint} className="sr-only">
        {redo ? t("redo.describe", { action: describeAction(t, redo) }) : t("redo.nothing")}
      </span>
      {/* Said aloud once the action has been reversed. */}
      <span className="sr-only" role="status">
        {announcement}
      </span>
      <ConfirmDialog
        isOpen={asking}
        title={t("undo.ask.title", { action: undo ? describeAction(t, undo) : "" })}
        body={t("undo.ask.body")}
        confirmLabel={t("undo.ask.confirm")}
        cancelLabel={t("undo.ask.cancel")}
        onConfirm={() => {
          setAsking(false);
          run.mutate("undoConfirmed");
        }}
        onCancel={() => setAsking(false)}
      />
    </div>
  );
}

function isEditingText(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) {
    return false;
  }
  return (
    target instanceof HTMLInputElement ||
    target instanceof HTMLTextAreaElement ||
    target instanceof HTMLSelectElement ||
    target.isContentEditable
  );
}
