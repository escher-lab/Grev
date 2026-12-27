// What is said of a folder that is no good place for a book.

import type { PlaceView } from "../../engine";
import type { Translate } from "../../i18n";

/** What is wrong with the place the open book is in, or null if nothing is. */
export function whereaboutsLine(t: Translate, place: PlaceView): string | null {
  switch (place.kind) {
    case "fine":
      return null;
    case "synced":
      return t("whereabouts.synced", { service: place.service ?? "none" });
    case "network":
      return t("whereabouts.network");
    case "reserved":
      return t("whereabouts.reserved");
  }
}
