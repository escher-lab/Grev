// How something repeats, as a form sets it: its first date, how often, on which day of the
// month, what happens at weekends, and when it ends. Then its next dates, worked out by the
// engine as the pattern is set, so a way of repeating can be tried before it is saved. A
// schedule's drawer and a repeating invoice's both use these.

import { useQuery } from "@tanstack/react-query";
import { useId } from "react";
import { keys, useEngine } from "../../app/context";
import type { Frequency, WeekendRule } from "../../engine";
import { readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { describeError, type MessageId, useT } from "../../i18n";
import { useDebounced } from "../register/data";
import { dayOf, type Ends, repeatOf, type ScheduleDraft } from "./draft";

export const FREQUENCIES: readonly Frequency[] = ["once", "daily", "weekly", "monthly", "yearly"];
const WEEKENDS: readonly WeekendRule[] = ["keep", "before", "after"];
const ENDS: readonly Ends[] = ["never", "after", "on"];

export function RepeatFields(props: {
  draft: ScheduleDraft;
  onDraft: (update: (current: ScheduleDraft) => ScheduleDraft) => void;
  /** The ways it may repeat; every one if left out. */
  frequencies?: readonly Frequency[];
  /** The first date's label, where "First date" would not say enough. */
  startsLabel?: string;
}) {
  const t = useT();
  const ids = {
    starts: useId(),
    every: useId(),
    interval: useId(),
    monthDay: useId(),
    weekend: useId(),
    ends: useId(),
    times: useId(),
    endsOn: useId(),
  };
  const { draft, onDraft } = props;
  const change = (patch: Partial<ScheduleDraft>) =>
    onDraft((current) => ({ ...current, ...patch }));
  const unit = draft.every === "once" ? null : (`schedule.unit.${draft.every}` as MessageId);
  const interval = Number.parseInt(draft.interval, 10) || 1;
  return (
    <div className="schedule-pattern">
      <div className="field">
        <label htmlFor={ids.starts}>{props.startsLabel ?? t("schedule.starts")}</label>
        <input
          id={ids.starts}
          type="date"
          value={draft.startsOn}
          onChange={(event) => {
            const startsOn = event.target.value;
            onDraft((current) => ({
              ...current,
              startsOn,
              // The day of the month follows the first date, unless set apart from it.
              monthDay:
                current.monthDay === dayOf(current.startsOn) ? dayOf(startsOn) : current.monthDay,
            }));
          }}
        />
      </div>
      <div className="field">
        <label htmlFor={ids.every}>{t("schedule.every")}</label>
        <select
          id={ids.every}
          value={draft.every}
          onChange={(event) => change({ every: event.target.value as Frequency })}
        >
          {(props.frequencies ?? FREQUENCIES).map((every) => (
            <option key={every} value={every}>
              {t(`schedule.every.${every}` as const)}
            </option>
          ))}
        </select>
      </div>
      {unit && (
        <div className="field">
          <label htmlFor={ids.interval}>{t("schedule.interval")}</label>
          <span className="schedule-interval">
            <input
              id={ids.interval}
              type="number"
              min={1}
              max={999}
              value={draft.interval}
              aria-describedby={`${ids.interval}-unit`}
              onChange={(event) => change({ interval: event.target.value })}
            />
            <span id={`${ids.interval}-unit`}>{t(unit, { count: interval })}</span>
          </span>
        </div>
      )}
      {draft.every === "monthly" && (
        <div className="field">
          <label htmlFor={ids.monthDay}>{t("schedule.monthDay")}</label>
          <select
            id={ids.monthDay}
            value={draft.monthDay === null ? "last" : String(draft.monthDay)}
            onChange={(event) =>
              change({
                monthDay: event.target.value === "last" ? null : Number(event.target.value),
              })
            }
          >
            {Array.from({ length: 31 }, (_, index) => index + 1).map((day) => (
              <option key={day} value={day}>
                {t("schedule.monthDay.day", { day })}
              </option>
            ))}
            <option value="last">{t("schedule.monthDay.last")}</option>
          </select>
        </div>
      )}
      {draft.every !== "once" && (
        <div className="field">
          <label htmlFor={ids.weekend}>{t("schedule.weekend")}</label>
          <select
            id={ids.weekend}
            value={draft.weekend}
            onChange={(event) => change({ weekend: event.target.value as WeekendRule })}
          >
            {WEEKENDS.map((weekend) => (
              <option key={weekend} value={weekend}>
                {t(`schedule.weekend.${weekend}` as const)}
              </option>
            ))}
          </select>
        </div>
      )}
      {draft.every !== "once" && (
        <div className="field">
          <label htmlFor={ids.ends}>{t("schedule.ends")}</label>
          <select
            id={ids.ends}
            value={draft.ends}
            onChange={(event) => change({ ends: event.target.value as Ends })}
          >
            {ENDS.map((ends) => (
              <option key={ends} value={ends}>
                {t(`schedule.ends.${ends}` as const)}
              </option>
            ))}
          </select>
        </div>
      )}
      {draft.every !== "once" && draft.ends === "after" && (
        <div className="field">
          <label htmlFor={ids.times}>{t("schedule.times")}</label>
          <input
            id={ids.times}
            type="number"
            min={1}
            value={draft.times}
            onChange={(event) => change({ times: event.target.value })}
          />
        </div>
      )}
      {draft.every !== "once" && draft.ends === "on" && (
        <div className="field">
          <label htmlFor={ids.endsOn}>{t("schedule.endsOn")}</label>
          <input
            id={ids.endsOn}
            type="date"
            value={draft.endsOn}
            onChange={(event) => change({ endsOn: event.target.value })}
          />
        </div>
      )}
    </div>
  );
}

/** The next dates a way of repeating gives; for a schedule being changed, those still to come. */
export function NextDates(props: { draft: ScheduleDraft }) {
  const engine = useEngine();
  const t = useT();
  const locale = readerLocale();
  const id = useId();
  const { draft } = props;
  const repeat = repeatOf(draft);
  const tried = useDebounced(
    repeat ? JSON.stringify({ repeat, startsOn: draft.startsOn, schedule: draft.id }) : "",
    250,
  );
  const dates = useQuery({
    queryKey: keys.scheduleDates(tried),
    queryFn: () => {
      const { repeat: pattern, startsOn, schedule } = JSON.parse(tried);
      return engine.scheduleDates({
        startsOn,
        repeat: pattern,
        count: 5,
        ...(schedule ? { schedule } : {}),
      });
    },
    enabled: tried !== "",
    retry: false,
  });
  return (
    <section className="schedule-dates" aria-labelledby={id}>
      <h3 id={id}>{t("schedule.next")}</h3>
      {dates.isError ? (
        <p className="field-error">{describeError(t, dates.error)}</p>
      ) : dates.data && dates.data.dates.length === 0 ? (
        <p className="muted">{t("schedule.next.none")}</p>
      ) : (
        <p role="status">
          {(dates.data?.dates ?? []).map((date) => formatDate(date, locale)).join(" · ")}
        </p>
      )}
    </section>
  );
}
