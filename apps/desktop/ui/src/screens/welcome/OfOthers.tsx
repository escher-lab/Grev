// What others made that Grev is built on: their names and their licences, as the file has them that
// lies beside the program. Each part is folded away under its name, as they are long.

import { useQuery } from "@tanstack/react-query";
import { useId } from "react";
import { keys } from "../../app/context";
import { Blocks } from "../../components/Blocks";
import { Icon } from "../../components/Icon";
import { type Block, blocksOf } from "../../format/blocks";
import { useT } from "../../i18n";

export function OfOthers() {
  const t = useT();
  const title = useId();
  // It is a long text that few people ask for, so it is no part of what the app starts with.
  const parts = useQuery({
    queryKey: keys.notices,
    queryFn: async () => {
      const notices = await import("../../../../../../THIRD-PARTY-NOTICES.md?raw");
      return partsOf(notices.default);
    },
  });
  return (
    <section className="fetch-section" aria-labelledby={title}>
      <h3 id={title}>{t("about.others")}</h3>
      <p>{t("about.others.hint")}</p>
      <div lang="en">
        {parts.data?.map(({ name, blocks }) => (
          <details key={name} className="drawer-more">
            <summary>
              <span className="drawer-more-mark">
                <Icon name="chevron" />
              </span>
              {name}
            </summary>
            <Blocks blocks={blocks} />
          </details>
        ))}
      </div>
    </section>
  );
}

/** The parts of the notices, each by its name. What comes before the first is about the file. */
function partsOf(notices: string): { name: string; blocks: Block[] }[] {
  const parts: { name: string; blocks: Block[] }[] = [];
  for (const block of blocksOf(notices)) {
    if (block.kind === "part") {
      parts.push({ name: block.text, blocks: [] });
    } else {
      parts.at(-1)?.blocks.push(block);
    }
  }
  return parts;
}
