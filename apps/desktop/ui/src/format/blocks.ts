// The shapes in a text that was written to be read as a file: what changed in a version of Grev, and
// the notices of what others made. There are few of them: the names of its parts, headings, points,
// paragraphs, and what stands between two fences and is kept as it is.

export type Block =
  | { kind: "part" | "heading" | "text" | "kept"; text: string }
  | { kind: "points"; points: string[] };

const FENCE = "```";

export function blocksOf(text: string): Block[] {
  const blocks: Block[] = [];
  let kept: string[] | null = null;
  // Whether the next line goes on with the last block, as it does unless an empty one comes first.
  let goesOn = false;
  for (const line of text.split(/\r?\n/)) {
    const last = goesOn ? blocks.at(-1) : undefined;
    if (kept !== null) {
      if (line === FENCE) {
        blocks.push({ kind: "kept", text: kept.join("\n") });
        kept = null;
      } else {
        kept.push(line);
      }
    } else if (line.startsWith(FENCE)) {
      kept = [];
      goesOn = false;
    } else if (line.trim() === "") {
      goesOn = false;
    } else if (line.startsWith("## ")) {
      blocks.push({ kind: "part", text: line.slice(3) });
      goesOn = false;
    } else if (line.startsWith("### ")) {
      blocks.push({ kind: "heading", text: line.slice(4) });
      goesOn = false;
    } else if (line.startsWith("- ")) {
      if (last?.kind === "points") {
        last.points.push(line.slice(2));
      } else {
        blocks.push({ kind: "points", points: [line.slice(2)] });
      }
      goesOn = true;
    } else if (last?.kind === "points") {
      last.points.push(`${last.points.pop()} ${line.trim()}`);
    } else if (last?.kind === "text") {
      last.text += ` ${line.trim()}`;
    } else {
      blocks.push({ kind: "text", text: line.trim() });
      goesOn = true;
    }
  }
  return blocks;
}
