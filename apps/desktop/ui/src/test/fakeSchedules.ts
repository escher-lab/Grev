// The stand-in engine's schedules: a weekly veg box that asks first and is due, and a
// monthly gym membership entered without asking. What is due is worked out for one fixed
// day, so the tests do not depend on the clock.

import type {
  AccountRef,
  Answer,
  Command,
  CommodityView,
  Frequency,
  Outcome,
  Query,
  RepeatView,
  ScheduleInput,
  SchedulesView,
  ScheduleView,
} from "../engine";

/** The day the stand-in counts schedules from. */
export const SCHEDULE_DAY = "2026-11-18";

export interface FakeSchedules {
  dispatch: (command: Command) => Outcome["result"] | null;
  query: (query: Query) => Answer | null;
  /** How many dates of schedules that ask first are due. */
  dueToAsk: () => number;
}

const repeat = (every: Frequency, monthDay: number | null = null): RepeatView => ({
  every,
  interval: 1,
  monthDay,
  weekend: "keep",
  times: null,
  endsOn: null,
});

/** A repeating invoice to the bakery, as its schedule has it: monthly, each one issued at once.
 * The first makes the account given for what is owed, where there is none yet. */
export function repeatingInvoice(
  template: string,
  currency: CommodityView,
  makes: AccountRef | null,
): ScheduleView {
  return {
    id: "schedule-invoice",
    description: "Harbor Lane Bakery (made up)",
    number: null,
    notes: "",
    currency,
    splits: [],
    startsOn: "2027-02-01",
    repeat: repeat("monthly", 1),
    next: "2027-02-01",
    done: 0,
    timesLeft: null,
    entry: "ask",
    daysAhead: 0,
    enabled: true,
    amount: "40.00",
    invoice: {
      template,
      contact: "contact-bakery",
      contactName: "Harbor Lane Bakery (made up)",
      issues: true,
      makes,
    },
  };
}

export function fakeSchedules(
  refOf: (path: string) => AccountRef,
  currency: CommodityView,
  /** One that makes invoices, beside the two that enter transactions. */
  invoices?: ScheduleView,
): FakeSchedules {
  const view = (
    id: string,
    description: string,
    from: string,
    to: string,
    amount: string,
    every: RepeatView,
    next: string,
    entry: ScheduleView["entry"],
  ): ScheduleView => ({
    id,
    description,
    number: null,
    notes: "",
    currency,
    splits: [
      { id: `${id}-to`, account: refOf(to), amount, memo: "" },
      { id: `${id}-from`, account: refOf(from), amount: `-${amount}`, memo: "" },
    ],
    startsOn: next,
    repeat: every,
    next,
    done: 0,
    timesLeft: null,
    entry,
    daysAhead: 0,
    enabled: true,
    amount,
    invoice: null,
  });
  let made = 2;
  let schedules: ScheduleView[] = [
    view(
      "schedule-1",
      "Veg box",
      "Assets:Checking",
      "Expenses:Groceries",
      "25.00",
      repeat("weekly"),
      "2026-11-16",
      "ask",
    ),
    view(
      "schedule-2",
      "Gym",
      "Assets:Checking",
      "Expenses:Dining out",
      "40.00",
      repeat("monthly", 1),
      "2026-12-01",
      "automatic",
    ),
    ...(invoices ? [invoices] : []),
  ];

  const due = (schedule: ScheduleView) =>
    schedule.enabled && schedule.next !== null && schedule.next <= SCHEDULE_DAY;

  const fromInput = (id: string, input: ScheduleInput): ScheduleView => {
    const moved = input.splits
      .filter((split) => !split.amount.startsWith("-"))
      .reduce((sum, split) => sum + Number(split.amount), 0);
    return {
      id,
      description: input.description,
      number: input.number ?? null,
      notes: input.notes ?? "",
      currency,
      splits: input.splits.map((split, index) => ({
        id: split.id ?? `${id}-${index}`,
        account: refOf(split.account),
        amount: split.amount,
        memo: split.memo ?? "",
      })),
      startsOn: input.startsOn,
      repeat: input.repeat,
      next: input.startsOn,
      done: 0,
      timesLeft: input.repeat.times,
      entry: input.entry,
      daysAhead: input.daysAhead,
      enabled: input.enabled,
      amount: moved.toFixed(2),
      invoice: null,
    };
  };

  const moveOn = (id: string) => {
    schedules = schedules.map((schedule) =>
      schedule.id === id && schedule.next
        ? { ...schedule, done: schedule.done + 1, next: after(schedule.next, schedule.repeat) }
        : schedule,
    );
  };

  return {
    dueToAsk: () =>
      schedules.filter((schedule) => schedule.entry === "ask" && due(schedule)).length,

    dispatch(command) {
      switch (command.type) {
        case "createSchedule": {
          made += 1;
          const id = `schedule-${made}`;
          schedules = [...schedules, fromInput(id, command)];
          return { type: "scheduleCreated", id };
        }
        case "editSchedule":
          schedules = schedules.map((schedule) =>
            schedule.id === command.id ? fromInput(command.id, command.schedule) : schedule,
          );
          return { type: "scheduleEdited", id: command.id };
        case "deleteSchedule":
          schedules = schedules.filter((schedule) => schedule.id !== command.id);
          return { type: "scheduleDeleted", id: command.id };
        case "enterScheduled":
        case "skipScheduled":
          for (const item of command.items) {
            moveOn(item.schedule);
          }
          return command.type === "enterScheduled"
            ? { type: "scheduledEntered", count: command.items.length, invoices: 0, drafts: 0 }
            : { type: "scheduledSkipped", count: command.items.length };
        default:
          return null;
      }
    },

    query(query) {
      switch (query.type) {
        case "schedules": {
          const listed: SchedulesView = {
            today: SCHEDULE_DAY,
            schedules: [...schedules].sort((a, b) => a.description.localeCompare(b.description)),
            due: schedules.filter(due).map((schedule) => ({
              scheduleId: schedule.id,
              date: schedule.next ?? "",
              automatic: schedule.entry === "automatic",
            })),
            upcoming: schedules.filter((schedule) => schedule.next && !due(schedule)).length,
            active: schedules.filter((schedule) => schedule.enabled && schedule.next).length,
          };
          return { type: "schedules", ...listed };
        }
        case "scheduleDates": {
          const dates: string[] = [];
          let date = query.startsOn;
          for (let index = 0; index < query.count; index += 1) {
            dates.push(date);
            if (query.repeat.every === "once") {
              break;
            }
            date = after(date, query.repeat);
          }
          return { type: "scheduleDates", dates };
        }
        default:
          return null;
      }
    },
  };
}

/** The date after `date` in a way of repeating, roughly as the engine works it out. */
function after(date: string, repeat: RepeatView): string {
  const [year = 2026, month = 1, day = 1] = date.split("-").map(Number);
  const step = repeat.interval;
  const shifted = (() => {
    switch (repeat.every) {
      case "daily":
        return new Date(Date.UTC(year, month - 1, day + step));
      case "weekly":
        return new Date(Date.UTC(year, month - 1, day + 7 * step));
      case "monthly":
        return new Date(Date.UTC(year, month - 1 + step, repeat.monthDay ?? day));
      case "yearly":
        return new Date(Date.UTC(year + step, month - 1, day));
      default:
        return new Date(Date.UTC(year, month - 1, day));
    }
  })();
  return shifted.toISOString().slice(0, 10);
}
