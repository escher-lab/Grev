// Where a book is to go, in the drawers that make one, bring one back or move one: the folder that is
// suggested, or another that the person chooses. A folder that something keeps in the cloud is warned
// about here, before anything is made. One where no book can be kept is refused as it is chosen, and
// the place stays what it was.

import { useMutation, useQuery } from "@tanstack/react-query";
import { useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { oneAtATime } from "../../components/oneAtATime";
import { WithPath } from "../../components/Words";
import type { PlaceView } from "../../engine";
import { describeError, useT } from "../../i18n";

export interface WhereItGoes {
  /** The place, or null until there is one. */
  place: PlaceView | null;
  isLooking: boolean;
  isChoosing: boolean;
  /** Why the last folder that was chosen could not be taken. */
  failure: unknown;
  choose: () => void;
}

/**
 * Where a new book is to go, or the open one if it is `moving`. The suggestion is asked for each
 * time `isOpen` comes to be, as a service may have taken that folder up since.
 */
export function useWhereItGoes(isOpen: boolean, moving = false): WhereItGoes {
  const engine = useEngine();
  const t = useT();
  const [chosen, setChosen] = useState<PlaceView | null>(null);
  const suggested = useQuery({
    queryKey: keys.booksPlace(moving),
    queryFn: () => engine.booksPlace(moving),
    enabled: isOpen,
    staleTime: 0,
  });
  const place = chosen ?? suggested.data ?? null;
  const choose = useMutation({
    mutationFn: () =>
      engine.chooseBooksPlace(t("where.window"), moving, place === null ? null : place.folder),
    onSuccess: (found) => {
      if (found !== null) {
        setChosen(found);
      }
    },
  });
  return {
    place,
    isLooking: place === null && suggested.isLoading,
    isChoosing: choose.isPending,
    failure: choose.error,
    choose: () => choose.mutate(),
  };
}

export function PlaceForBook(props: {
  where: WhereItGoes;
  /** Whether the drawer is at something else, so that the place cannot change now. */
  isBusy?: boolean;
}) {
  const t = useT();
  const shown = useId();
  const { place, isLooking, isChoosing, failure, choose } = props.where;
  return (
    <fieldset className="book-place">
      <legend>{t("where.title")}</legend>
      <div role="status">
        {place ? (
          <>
            <p id={shown} className="status keeping-folder">
              <Icon name="folder" />
              <span>
                <WithPath text={place.folder} />
              </span>
            </p>
            {place.kind === "synced" && (
              <div className="banner banner-warning">
                <Icon name="warning" />
                <span>{t("where.synced", { service: place.service ?? "none" })}</span>
              </div>
            )}
          </>
        ) : (
          <p id={shown}>{t(isLooking ? "where.looking" : "where.none")}</p>
        )}
      </div>
      <p className="field-hint">{t("where.hint")}</p>
      {failure ? (
        <div className="banner banner-negative" role="alert">
          <Icon name="error" />
          <span>{describeError(t, failure)}</span>
        </div>
      ) : null}
      <button
        type="button"
        className="btn"
        aria-describedby={shown}
        disabled={props.isBusy}
        {...oneAtATime(isChoosing, choose)}
      >
        {t(place ? "where.another" : "where.choose")}
      </button>
    </fieldset>
  );
}
