// How a line's proposal is shown: where it would go, in words that may wrap, and how sure the
// inbox is, always as an icon and a word, never by colour alone.

import { Icon, type IconName } from "../../components/Icon";
import { WithNumbers, WithPath } from "../../components/Words";
import type { Proposal, ProposalLevel } from "../../engine";
import { formatDate, listOf } from "../../format/entry";
import { describeItem, type MessageId, type Translate } from "../../i18n";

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

/** The most items a payment in the list names. Of more, it names the first and counts the rest,
 * which the line in full lists. */
const NAMED = 3;

/** Where a line's money would go, as the account column shows it. */
export function Destination(props: { proposal: Proposal; t: Translate; locale: string }) {
  const { proposal, t, locale } = props;
  switch (proposal.type) {
    case "account":
      return <WithPath text={proposal.account.path} />;
    case "match": {
      const date = formatDate(proposal.date, locale);
      const text = t("proposal.account.match", { description: proposal.description, date });
      return <WithNumbers text={text} numbers={[date]} />;
    }
    case "transfer":
      return <WithPath text={t("proposal.account.transfer", { account: proposal.account.path })} />;
    case "duplicate": {
      const text = t("proposal.account.duplicate", { file: proposal.fileName });
      return <WithNumbers text={text} numbers={[proposal.fileName]} />;
    }
    case "payment": {
      const { kind, contactName: contact, items } = proposal;
      if (items.length === 0) {
        return t("proposal.account.paymentOnAccount", { kind, contact });
      }
      const named = items.length > NAMED ? items.slice(0, NAMED - 1) : items;
      const words = named.map((item) => describeItem(t, item, locale));
      if (named.length < items.length) {
        const count = items.length - named.length;
        words.push(t("proposal.account.payment.more", { count }));
      }
      return (
        <WithNumbers
          text={t("proposal.account.payment", { kind, contact, items: listOf(words, locale) })}
          numbers={named.map((item) => item.number || formatDate(item.date, locale))}
        />
      );
    }
    case "nothing":
      return t("proposal.account.nothing");
  }
}
