// A book's copies, one of which is chosen: each by when it was made, with why, and with what it
// holds, which is how a person tells the one they want. One that cannot be chosen says why.

import type { BackupView } from "../../engine";
import { readerLocale } from "../../format/amount";
import { useT } from "../../i18n";
import { canChoose, copyLine, copyName, copyNote } from "./words";

export function CopyChoices(props: {
  legend: string;
  copies: readonly BackupView[];
  /** The name of the one chosen, if it is one of these. */
  chosen: string | undefined;
  onChoose: (copy: BackupView) => void;
  /** What the choice is called among the page's others. Lists that share it are one choice. */
  group: string;
  isDisabled: boolean;
}) {
  const t = useT();
  const locale = readerLocale();
  return (
    <fieldset className="beginnings" disabled={props.isDisabled}>
      <legend>{props.legend}</legend>
      {props.copies.map((copy) => {
        const note = copyNote(t, copy);
        return (
          <label key={copy.name} className="check beginning">
            <input
              type="radio"
              name={props.group}
              value={copy.name}
              disabled={!canChoose(copy)}
              checked={copy.name === props.chosen}
              onChange={() => props.onChoose(copy)}
            />
            <span>
              {copyName(copy, locale)}
              <span className="field-hint">{copyLine(t, copy, locale)}</span>
              {note && <span className="field-hint">{note}</span>}
            </span>
          </label>
        );
      })}
    </fieldset>
  );
}
