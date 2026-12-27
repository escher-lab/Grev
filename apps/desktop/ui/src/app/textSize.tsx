// How large everything on the screen is. It is kept on this computer, chosen on the Settings page,
// and changed from anywhere with Ctrl and + or −, as in a browser.

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import type { InterfaceSettings } from "../engine";
import { useT } from "../i18n";
import { keys, useEngine, useProblems } from "./context";

/** The sizes there are, in per cent, smallest first: those the engine keeps. */
export const TEXT_SIZES: readonly number[] = [100, 110, 125, 150, 175];

/** The size everything has until another is chosen. */
const USUAL = 100;

/** The size chosen, once it is known, and a way to choose another. */
export function useTextSize(): { size: number | undefined; choose: (size: number) => void } {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const settings = useQuery({
    queryKey: keys.interface,
    queryFn: () => engine.interfaceSettings(),
  });
  const save = useMutation({
    mutationFn: (size: number) => engine.saveTextSize(size),
    // One after another, so that the last one chosen is the one that stays.
    scope: { id: "text-size" },
    // Taken as chosen at once: the next press of a key goes on from there.
    onMutate: (size) => {
      queryClient.setQueryData<InterfaceSettings>(keys.interface, { textSize: size });
    },
    onError: (error) => {
      problems.report(error);
      void queryClient.invalidateQueries({ queryKey: keys.interface });
    },
  });
  return { size: settings.data?.textSize, choose: save.mutate };
}

/** What a key asks for with Ctrl held: one step larger or smaller, or the usual size again. */
function askedBy(key: string): "larger" | "smaller" | "usual" | null {
  switch (key) {
    // The same key with and without Shift, as it is hard to tell which a keyboard needs for +.
    case "+":
    case "=":
      return "larger";
    case "-":
    case "_":
      return "smaller";
    case "0":
      return "usual";
    default:
      return null;
  }
}

/**
 * Listens for the keys that make everything larger or smaller, on every screen and in text fields
 * too, and says the size aloud. A browser does this by itself, so there the keys are left to it.
 */
export function TextSizeKeys() {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const { choose } = useTextSize();
  const [said, setSaid] = useState("");

  useEffect(() => {
    if (!engine.enlargesPage) {
      return;
    }
    function onKeyDown(event: KeyboardEvent) {
      // Ctrl and Alt together are AltGr, which types.
      if (!(event.ctrlKey || event.metaKey) || event.altKey) {
        return;
      }
      const asked = askedBy(event.key);
      if (asked === null) {
        return;
      }
      event.preventDefault();
      const size = queryClient.getQueryData<InterfaceSettings>(keys.interface)?.textSize;
      if (size === undefined) {
        return;
      }
      const next =
        asked === "usual"
          ? USUAL
          : asked === "larger"
            ? TEXT_SIZES.find((one) => one > size)
            : TEXT_SIZES.findLast((one) => one < size);
      if (next !== undefined && next !== size) {
        choose(next);
      }
      setSaid(
        t("textSize.now", { size: next ?? size, end: next === undefined ? asked : "between" }),
      );
    }
    // Ahead of whatever has the focus, which may keep a key to itself, as a menu does.
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [engine, queryClient, choose, t]);

  // Heard over an open drawer as well: marked so, it is not hidden with the rest of the page.
  return (
    <span className="sr-only" role="status" data-live-announcer="true">
      {said}
    </span>
  );
}
