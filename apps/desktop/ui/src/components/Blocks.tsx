// A text that was written to be read as a file, with each of its shapes shown as what it is.

import type { Block } from "../format/blocks";

export function Blocks({ blocks }: { blocks: readonly Block[] }) {
  return (
    <div className="blocks">
      {blocks.map((block, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: a fixed text, never sorted or cut.
        <Shown key={index} block={block} />
      ))}
    </div>
  );
}

function Shown({ block }: { block: Block }) {
  switch (block.kind) {
    case "points":
      return (
        <ul>
          {block.points.map((point, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: a fixed text, never sorted or cut.
            <li key={index}>
              <Words text={point} />
            </li>
          ))}
        </ul>
      );
    case "kept":
      return <p className="kept-text">{block.text}</p>;
    case "text":
      return (
        <p>
          <Words text={block.text} />
        </p>
      );
    default:
      return (
        <h4>
          <Words text={block.text} />
        </h4>
      );
  }
}

/** A line's words. Those between two pairs of stars stand out, and the marks of code are left off. */
function Words({ text }: { text: string }) {
  return text
    .replaceAll("`", "")
    .split("**")
    .map((words, index) =>
      // biome-ignore lint/suspicious/noArrayIndexKey: a fixed text, never sorted or cut.
      index % 2 === 1 ? <strong key={index}>{words}</strong> : words,
    );
}
