import { describe, expect, it } from "vitest";
import { namesBelow, textWidth, tickWords, valueAxis } from "./axis";

/** What an axis over these figures says beside its lines, from the lowest up. */
function lines(values: readonly number[], fromNought = true, locale = "en-US"): string[] {
  const { ticks } = valueAxis(values, 0, 240, fromNought);
  return ticks.map(tickWords(ticks, locale));
}

describe("a chart's value axis", () => {
  it("has a line for nought alone where there is nothing yet", () => {
    expect(lines([])).toEqual(["0"]);
    expect(lines([0, 0, 0])).toEqual(["0"]);
    expect(lines([0, 0], false)).toEqual(["0"]);
  });

  it("writes figures in full below ten thousand, and short from there", () => {
    expect(lines([3_200, 1_850])).toEqual(["0", "1,000", "2,000", "3,000", "4,000"]);
    expect(lines([32_000])).toEqual(["0", "10K", "20K", "30K", "40K"]);
    expect(lines([-4_000, 1_150_000])).toEqual(["-500K", "0", "500K", "1M", "1.5M"]);
  });

  it("tells lines apart that lie close together", () => {
    expect(lines([1_655_000, 1_712_000], false)).toEqual([
      "1.64M",
      "1.66M",
      "1.68M",
      "1.7M",
      "1.72M",
    ]);
    expect(lines([1_000_000, 1_000_009], false)).toEqual([
      "1,000,000",
      "1,000,002",
      "1,000,004",
      "1,000,006",
      "1,000,008",
      "1,000,010",
    ]);
    expect(lines([0.9])).toEqual(["0.00", "0.20", "0.40", "0.60", "0.80", "1.00"]);
  });

  it("never says the same of two lines, nor rounds one", () => {
    for (const locale of ["en-US", "de-DE", "ja-JP", "en-IN"]) {
      for (const most of [0.03, 1, 3, 17, 990, 9_999, 10_001, 104_500, 1_049_000, 3_000_000_000]) {
        for (const least of [0, most * 0.4, most * 0.97, most * 0.9999]) {
          const words = lines([least, most], least === 0, locale);
          expect(new Set(words).size, `${locale}: ${words.join(" ")}`).toBe(words.length);
          expect(words.length).toBeGreaterThan(2);
        }
      }
    }
  });
});

describe("the names under a chart", () => {
  /** What a chart this wide says under so many months, whose figures begin 45 from its edge. */
  function below(count: number, width: number) {
    const step = (width - 4 - 45) / count;
    const labels = Array.from({ length: count }, (_, at) => `Dec ${2000 + at}`);
    return namesBelow(labels, (index) => 45 + step * (index + 0.5), width);
  }

  it("are all there where there is room, and otherwise always the latest", () => {
    expect(below(4, 640).map((name) => name.label)).toEqual([
      "Dec 2000",
      "Dec 2001",
      "Dec 2002",
      "Dec 2003",
    ]);
    const some = below(24, 640);
    expect(some.length).toBeLessThan(24);
    expect(some.at(-1)?.label).toBe("Dec 2023");
  });

  it("stay on the chart and clear of each other, however many there are", () => {
    for (const count of [1, 2, 7, 12, 24, 53, 120, 400]) {
      for (const width of [300, 417, 640, 1200]) {
        const names = below(count, width);
        expect(names.at(-1)?.index).toBe(count - 1);
        for (const [at, name] of names.entries()) {
          const half = textWidth(name.label) / 2;
          expect(name.x - half).toBeGreaterThanOrEqual(0);
          expect(name.x + half).toBeLessThanOrEqual(width);
          const next = names[at + 1];
          expect((next?.x ?? Number.POSITIVE_INFINITY) - name.x).toBeGreaterThan(2 * half);
        }
      }
    }
  });

  it("leave out points without a name, and nothing else where each was chosen", () => {
    const labels = ["2025", "", "", "2026", "", ""];
    const names = namesBelow(labels, (index) => 60 + index * 20, 200, true);
    expect(names.map((name) => name.label)).toEqual(["2025", "2026"]);
  });
});
