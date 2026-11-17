// Undo and redo, on the ink bar and on the keyboard.
//
// Both are ordinary commands to the engine. Every action is recorded as a change set
// that holds what each row was before and after, so anything can be reversed, and the
// reversal is itself recorded.

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useEffect, useId, useRef, useState } from "react";
import { Icon } from "../components/Icon";
import type { UndoState } from "../engine";
import { describeAction, useT } from "../i18n";
import { keys, useEngine, useProblems } from "./context";

type Direction = "undo" | "redo";

export function UndoRedo({ state }: { state: UndoState | null }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const [announcement, setAnnouncement] = useState("");
  const undoHint = useId();
  const redoHint = useId();

  const run = useMutation({
    mutationFn: (direction: Direction) => engine.dispatch({ type: direction }),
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
    onError: problems.report,
  });

  const undo = state?.undo ?? null;
  const redo = state?.redo ?? null;
  const busy = run.isPending;

  // The keyboard handler is attached once and reads the latest state through this.
  const latest = useRef({ undo, redo, busy, mutate: run.mutate });
  latest.current = { undo, redo, busy, mutate: run.mutate };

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
        now.mutate(direction);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  return (
    <div className="topbar-actions">
      <button
        type="button"
        className="bar-button"
        disabled={undo === null || busy}
        aria-describedby={undoHint}
        onClick={() => run.mutate("undo")}
      >
        <Icon name="undo" />
        {t("undo.label")}
      </button>
      <button
        type="button"
        className="bar-button"
        disabled={redo === null || busy}
        aria-describedby={redoHint}
        onClick={() => run.mutate("redo")}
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
