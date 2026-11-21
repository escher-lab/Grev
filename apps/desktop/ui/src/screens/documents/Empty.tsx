// What the documents screens say when they have no documents to show: none fit the filter, none
// are left to review, or the book has none yet.

import { Icon } from "../../components/Icon";
import { useT } from "../../i18n";

export function DocumentsEmpty(props: {
  /** Whether this is the review, where an empty list means all is done. */
  review: boolean;
  total: number;
  filtered: boolean;
  onAdd: () => void;
  onShowAll: () => void;
}) {
  const t = useT();
  if (props.filtered) {
    return (
      <div className="card">
        <div className="empty">
          <h3>{t("documents.noMatch.title")}</h3>
          <p>{t("documents.noMatch.body")}</p>
          <button type="button" className="btn" onClick={props.onShowAll}>
            {t("documents.noMatch.showAll")}
          </button>
        </div>
      </div>
    );
  }
  if (props.review && props.total > 0) {
    return (
      <div className="card">
        <div className="empty">
          <h3>{t("documents.reviewed.title")}</h3>
          <p>{t("documents.reviewed.body")}</p>
        </div>
      </div>
    );
  }
  return (
    <div className="card pattern-blocks">
      <div className="empty">
        <h3>{t("documents.empty.title")}</h3>
        <p>{t("documents.empty.body")}</p>
        <button type="button" className="btn btn-primary" onClick={props.onAdd}>
          <Icon name="upload" />
          {t("documents.add")}
        </button>
      </div>
    </div>
  );
}
