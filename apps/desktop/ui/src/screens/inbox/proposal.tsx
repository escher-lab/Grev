// How a line's proposal is shown: where it would go, and how sure the inbox is, always as
// an icon and a word, never by colour alone.

import { Icon, type IconName } from "../../components/Icon";
import type { Proposal, ProposalLevel } from "../../engine";
import { formatDate, listOf } from "../../format/entry";
import type { MessageId, Translate } from "../../i18n";

const LEVELS: Record<ProposalLevel, { icon: IconName; word: MessageId; tone: string }> = {
  ready: { icon: "checkCircle", word: "level.ready", tone: "status-positive" },
  check: { icon: "eye", word: "level.check", tone: "" },
  choose: { icon: "question", word: "level.choose", tone: "" },
  duplicate: { icon: "copy", word: "level.duplicate", tone: "status-warning" },
};

/** How sure the inbox is, as a status: an icon and a word. */
export function LevelStatus({ level, t }: { level: ProposalLevel; t: Translate }) {
  const shown = LEVELS[level];
  return (
    <span className={`status inbox-level ${shown.tone}`.trim()}>
      <Icon name={shown.icon} size={18} />
      {t(shown.word)}
    </span>
  );
}

/** Why the inbox proposes what it does, in a few words. */
export function reasonFor(t: Translate, proposal: Proposal): string {
  switch (proposal.type) {
    case "account":
      switch (proposal.source) {
        case "rule":
          return t("proposal.rule", { rule: proposal.rule ?? "" });
        case "learned":
          return t("proposal.learned", { count: proposal.examples });
        case "chosen":
          return t("proposal.chosen");
        case "statement":
          return t("proposal.statement");
      }
      return "";
    case "match":
      return t("proposal.match");
    case "transfer":
      return t("proposal.transfer");
    case "duplicate":
      return t("proposal.duplicate");
    case "payment":
      return t("proposal.payment");
    case "nothing":
      return t("proposal.nothing");
  }
}

/** Where a line's money would go, as the account column shows it. */
export function destinationFor(t: Translate, proposal: Proposal, locale: string): string {
  switch (proposal.type) {
    case "account":
      return proposal.account.path;
    case "match":
      return t("proposal.account.match", {
        description: proposal.description,
        date: formatDate(proposal.date, locale),
      });
    case "transfer":
      return t("proposal.account.transfer", { account: proposal.account.path });
    case "duplicate":
      return t("proposal.account.duplicate", { file: proposal.fileName });
    case "payment":
      return proposal.items.length === 0
        ? t("proposal.account.paymentOnAccount", {
            kind: proposal.kind,
            contact: proposal.contactName,
          })
        : t("proposal.account.payment", {
            kind: proposal.kind,
            contact: proposal.contactName,
            numbers: listOf(
              proposal.items.map((item) => item.number),
              locale,
            ),
          });
    case "nothing":
      return t("proposal.account.nothing");
  }
}
