import { describe, expect, it } from "vitest";
import { blocksOf } from "./blocks";

describe("the shapes in a plain text", () => {
  it("are its parts, headings, paragraphs and points, whose lines run on", () => {
    const text = [
      "## Crates",
      "",
      "Each with its licence, and",
      "whose it is.",
      "",
      "### The first",
      "- **one 1.0**, MIT, by somebody",
      "  with a long name",
      "- two 2.0",
      "",
      "That was all.",
    ].join("\n");
    expect(blocksOf(text)).toEqual([
      { kind: "part", text: "Crates" },
      { kind: "text", text: "Each with its licence, and whose it is." },
      { kind: "heading", text: "The first" },
      { kind: "points", points: ["**one 1.0**, MIT, by somebody with a long name", "two 2.0"] },
      { kind: "text", text: "That was all." },
    ]);
  });

  it("keep what stands between two fences as it is", () => {
    const text = "Under this licence:\n```text\n## 1. Terms\n\n  - as is\n```\nIt is short.\n";
    expect(blocksOf(text)).toEqual([
      { kind: "text", text: "Under this licence:" },
      { kind: "kept", text: "## 1. Terms\n\n  - as is" },
      { kind: "text", text: "It is short." },
    ]);
  });

  it("begin another list or paragraph after an empty line, whoever wrote the file", () => {
    expect(blocksOf("- one\r\n\r\n- two\r\n")).toEqual([
      { kind: "points", points: ["one"] },
      { kind: "points", points: ["two"] },
    ]);
    expect(blocksOf("")).toEqual([]);
  });
});
