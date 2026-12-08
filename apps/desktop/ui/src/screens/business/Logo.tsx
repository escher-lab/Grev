// The business's logo: the picture kept, shown with the business's details, and chosen in their
// drawer. A picture chosen there is kept with the book when the details are saved, in the same
// step, so undo takes both back together.

import { useQuery } from "@tanstack/react-query";
import { useId, useRef, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import type { DocumentFile } from "../../engine";
import { useT } from "../../i18n";
import { toBase64 } from "../inbox/layout";

/** The pictures a document can show. */
const PICTURES = "image/png,image/jpeg,image/gif,image/webp";

/** The logo kept, by its document's id, as a picture. */
export function LogoPicture(props: { id: string }) {
  const engine = useEngine();
  const t = useT();
  const original = useQuery({
    queryKey: keys.logo(props.id),
    queryFn: () => engine.documentOriginal(props.id),
  });
  if (!original.data) {
    return null;
  }
  return (
    <img
      className="business-logo"
      src={`data:${original.data.mediaType};base64,${original.data.content}`}
      alt={t("businessDetails.logo.alt")}
    />
  );
}

/** Choosing the logo: the one kept, a picture chosen to keep, or none. */
export function LogoField(props: {
  /** The logo kept, by its document's id; empty for none. */
  logo: string;
  /** A picture chosen to keep in its place. */
  file: DocumentFile | undefined;
  onChange: (logo: string, file: DocumentFile | undefined) => void;
}) {
  const t = useT();
  const legendId = useId();
  const hintId = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  const chooseRef = useRef<HTMLButtonElement>(null);
  // How a picture chosen here is shown before it is kept.
  const [chosen, setChosen] = useState<string | null>(null);
  const has = props.file !== undefined || props.logo !== "";

  async function choose(file: File | undefined) {
    if (!file) {
      return;
    }
    const content = toBase64(new Uint8Array(await file.arrayBuffer()));
    setChosen(`data:${file.type || "image/png"};base64,${content}`);
    props.onChange(props.logo, { fileName: file.name, content });
  }

  return (
    <fieldset className="logo-field" aria-labelledby={legendId} aria-describedby={hintId}>
      <legend id={legendId}>{t("businessDetails.logo")}</legend>
      <input
        ref={inputRef}
        type="file"
        className="sr-only"
        tabIndex={-1}
        aria-hidden="true"
        accept={PICTURES}
        onChange={(event) => {
          void choose(event.target.files?.[0]);
          // The same file can be chosen again after it was removed.
          event.target.value = "";
        }}
      />
      <div className="logo-shown">
        {props.file && chosen ? (
          <>
            <img className="business-logo" src={chosen} alt={t("businessDetails.logo.alt")} />
            <span>{t("businessDetails.logo.chosen", { name: props.file.fileName })}</span>
          </>
        ) : props.logo !== "" ? (
          <LogoPicture id={props.logo} />
        ) : (
          <span className="muted">{t("businessDetails.logo.none")}</span>
        )}
      </div>
      <div className="business-actions">
        <button
          ref={chooseRef}
          type="button"
          className="btn"
          onClick={() => inputRef.current?.click()}
        >
          <Icon name="upload" />
          {t(has ? "businessDetails.logo.another" : "businessDetails.logo.choose")}
        </button>
        {has && (
          <button
            type="button"
            className="btn"
            onClick={() => {
              setChosen(null);
              props.onChange("", undefined);
              // This button goes with the logo; the keyboard's place moves to the one left.
              chooseRef.current?.focus();
            }}
          >
            <Icon name="close" />
            {t("businessDetails.logo.remove")}
          </button>
        )}
      </div>
      <span id={hintId} className="field-hint">
        {t("businessDetails.logo.hint")}
      </span>
    </fieldset>
  );
}
