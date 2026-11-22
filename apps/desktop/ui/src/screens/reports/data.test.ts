// The dates a report moves to with "Earlier dates" and "Later dates", and how its address is
// read back.

import { describe, expect, it } from "vitest";
import { addMonths, readReportSearch, shifted } from "./data";

describe("a report's dates", () => {
  it("move by whole months, holding to the end of a month", () => {
    expect(addMonths("2026-01-31", 1)).toBe("2026-02-28");
    expect(addMonths("2026-02-28", 1)).toBe("2026-03-31");
    expect(addMonths("2026-03-15", -3)).toBe("2025-12-15");
  });

  it("step by the length of what is shown", () => {
    // A calendar year, a quarter and a month.
    expect(shifted("2026-01-01", "2026-12-31", -1)).toEqual({
      from: "2025-01-01",
      to: "2025-12-31",
    });
    expect(shifted("2026-04-01", "2026-06-30", 1)).toEqual({
      from: "2026-07-01",
      to: "2026-09-30",
    });
    expect(shifted("2026-02-01", "2026-02-28", 1)).toEqual({
      from: "2026-03-01",
      to: "2026-03-31",
    });
    // A financial year starting 6 April.
    expect(shifted("2025-04-06", "2026-04-05", -1)).toEqual({
      from: "2024-04-06",
      to: "2025-04-05",
    });
    // Any other span moves by its days.
    expect(shifted("2026-11-10", "2026-11-16", 1)).toEqual({
      from: "2026-11-17",
      to: "2026-11-23",
    });
  });

  it("are read back from the address, leaving out what does not make sense", () => {
    expect(
      readReportSearch({
        preset: "last_12_months",
        by: "quarter",
        depth: "2",
        zero: "1",
        q: "rent",
        from: "not a date",
        compare: "sometimes",
      }),
    ).toEqual({ preset: "last_12_months", by: "quarter", depth: 2, zero: 1, q: "rent" });
  });
});
