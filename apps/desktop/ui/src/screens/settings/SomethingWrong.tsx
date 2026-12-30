// What to do when something goes wrong: copying the details for a report, and seeing first what would
// be copied. Grev itself sends them nowhere.

import { useMutation } from "@tanstack/react-query";
import { useId, useState } from "react";
import { useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { oneAtATime } from "../../components/oneAtATime";
import { describeError, useT } from "../../i18n";
import { SOURCE_ADDRESS } from "../welcome/AboutDrawer";

export function SomethingWrong() {
  const engine = useEngine();
  const t = useT();
  const title = useId();
  const [details, setDetails] = useState("");
  // They are read anew each time, as something may have gone wrong since.
  const read = useMutation({
    mutationFn: () => engine.reportDetails(),
    onSuccess: setDetails,
  });
  const copy = useMutation({
    mutationFn: async () => navigator.clipboard.writeText(await read.mutateAsync()),
  });
  return (
    <section className="keeping-section" aria-labelledby={title}>
      <h2 id={title}>{t("fault.title")}</h2>
      <p className="muted keeping-hint">{t("fault.hint")}</p>
      <p className="muted keeping-hint">
        {t("fault.report", { address: `${SOURCE_ADDRESS}/issues` })}
      </p>
      <div className="keeping-actions">
        <button type="button" className="btn" {...oneAtATime(copy.isPending, () => copy.mutate())}>
          <Icon name="copy" />
          {t("fault.copy")}
        </button>
        <span className="settings-said" role="status">
          {copy.isSuccess ? t("fault.copied") : ""}
        </span>
      </div>
      {(read.isError || copy.isError) && (
        <div className="banner banner-negative" role="alert">
          <Icon name="error" />
          <span>{read.isError ? describeError(t, read.error) : t("fault.notCopied")}</span>
        </div>
      )}
      <details
        className="drawer-more"
        onToggle={(event) => {
          if (event.currentTarget.open) {
            read.mutate();
          }
        }}
      >
        <summary>
          <span className="drawer-more-mark">
            <Icon name="chevron" />
          </span>
          {t("fault.see")}
        </summary>
        {/* biome-ignore lint/a11y/noNoninteractiveTabindex: a long text, scrolled by keyboard. */}
        <pre className="report-details" tabIndex={0}>
          {details}
        </pre>
      </details>
    </section>
  );
}
