// A saved report opened by its address: it is shown on the screen it was saved from, with the
// options it was saved with, and that screen says it is the saved report.

import { useQuery } from "@tanstack/react-query";
import { getRouteApi, Link, useNavigate } from "@tanstack/react-router";
import { useEffect } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { describeError, useT } from "../../i18n";
import { businessSearchOf } from "./business";
import { reportSearchOf } from "./data";
import { exploreSearchOf } from "./explore";
import { investmentSearchOf } from "./investment";

const route = getRouteApi("/reports/saved/$id");

export function SavedReportScreen() {
  const { id } = route.useParams();
  const navigate = useNavigate();
  const engine = useEngine();
  const t = useT();
  const saved = useQuery({
    queryKey: keys.savedReport(id),
    queryFn: () => engine.savedReport(id),
    retry: false,
  });

  useEffect(() => {
    const definition = saved.data?.definition;
    if (!definition) {
      return;
    }
    if (definition.kind === "statement") {
      void navigate({
        to: "/reports/$report",
        params: { report: definition.report },
        search: { ...reportSearchOf(definition), saved: id },
        replace: true,
      });
    } else if (definition.kind === "business") {
      void navigate({
        to: "/reports/business/$report",
        params: { report: definition.report },
        search: { ...businessSearchOf(definition), saved: id },
        replace: true,
      });
    } else if (definition.kind === "investment") {
      void navigate({
        to: "/reports/investments/$report",
        params: { report: definition.report },
        search: { ...investmentSearchOf(definition), saved: id },
        replace: true,
      });
    } else {
      void navigate({
        to: "/reports/explore",
        search: { ...exploreSearchOf(definition), saved: id },
        replace: true,
      });
    }
  }, [saved.data, id, navigate]);

  return (
    <main className="main">
      <div className="page report-page">
        <ProblemBanner />
        <p className="report-back">
          <Link to="/reports">
            <Icon name="chevronLeft" size={18} />
            {t("report.back")}
          </Link>
        </p>
        {saved.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, saved.error)}</span>
          </div>
        ) : (
          <p className="sr-only" role="status">
            {t("report.loading")}
          </p>
        )}
      </div>
    </main>
  );
}
