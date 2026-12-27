// What came of adding files, in one sentence for the status line.

import { describe, expect, it } from "vitest";
import { createI18n, type Translate } from "../../i18n";
import { addedSentence } from "./words";

const i18n = createI18n();
const t: Translate = (id, values) => i18n._(id, values);

describe("what came of adding files", () => {
  it("tells a file the book has already from one whose own had gone", () => {
    const again = {
      id: "d1",
      fileName: "boiler.pdf",
      title: "Boiler manual",
      addedAt: "2026-12-20T17:00:00Z",
    };
    const told = (putBack: boolean) =>
      addedSentence(t, { added: [], duplicates: [{ ...again, putBack }], refused: [] });

    expect(told(false)).toBe("boiler.pdf is already in the book, as “Boiler manual”.");
    expect(told(true)).toBe(
      "boiler.pdf is back in its place: the original of “Boiler manual” was missing or altered.",
    );
  });
});
