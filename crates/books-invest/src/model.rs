//! What the lots are worked out from.

use std::collections::{HashMap, HashSet};

use books_domain::{AccountId, CommodityId, Date, SplitId, TransactionId};

/// How an account works out the cost of what it sells.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Method {
    /// The oldest shares go first.
    #[default]
    Fifo,
    /// The newest shares go first.
    Lifo,
    /// Every share costs the same: what the account's shares cost, over how many there are.
    /// For how long each was held, the oldest go first.
    Average,
    /// The lots a person chose for each sale; whatever a sale does not say, the oldest first.
    Chosen,
}

impl Method {
    pub const ALL: [Method; 4] = [Method::Fifo, Method::Lifo, Method::Average, Method::Chosen];

    /// The code stored in the book.
    pub const fn as_str(self) -> &'static str {
        match self {
            Method::Fifo => "fifo",
            Method::Lifo => "lifo",
            Method::Average => "average",
            Method::Chosen => "chosen",
        }
    }

    pub fn from_stored(text: &str) -> Option<Method> {
        Self::ALL.into_iter().find(|method| method.as_str() == text)
    }
}

/// An account that holds a security.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Holding {
    pub account: AccountId,
    /// The security it holds.
    pub commodity: CommodityId,
    pub method: Method,
}

/// One split of a transaction.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Leg {
    pub id: SplitId,
    pub account: AccountId,
    /// In the account's commodity: shares, for an account holding a security.
    pub quantity: i64,
    /// In the transaction's currency.
    pub value: i64,
}

/// What a transaction is, where its shape alone would not say.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum EventKind {
    /// Read by its shape: shares in at a cost, shares out, the same shares moved, or cost alone.
    /// Shares in or out with no value, where some are held, are a split.
    #[default]
    Plain,
    /// A gain posted on its own for a sale elsewhere, as GnuCash posts them. The sale has the
    /// lots already, so it changes none of them.
    PostedGain,
    /// A split or a reverse split: each lot's shares times new over old, its cost and date kept.
    /// Without a ratio, the shares held before and after give it. Money that came out of the
    /// account besides is cash in lieu of a fraction, sold from the newest lot.
    Split { ratio: Option<(i64, i64)> },
    /// Old shares given up for new shares of another security: every lot passes, dates and
    /// cost, and any money received besides is a sale of a part of them.
    Merger,
    /// New shares of another security received while keeping the old: a part of each lot's cost
    /// passes to the new shares, which keep the lot's date. The part is the portion given, or
    /// else the value that left the old shares' account.
    SpinOff { portion: Option<(i64, i64)> },
}

/// A transaction that touches an account holding a security, with all its splits.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Event {
    pub id: TransactionId,
    pub date: Date,
    /// The currency every leg's value is counted in.
    pub currency: CommodityId,
    pub legs: Vec<Leg>,
    pub kind: EventKind,
}

/// Everything the lots are worked out from.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Inputs {
    /// Every account holding a security, by its id.
    pub holdings: HashMap<AccountId, Holding>,
    /// Income accounts realized gains are posted to. A split to one of them inside a sale is a
    /// gain already posted, and part of the sale's proceeds.
    pub gains_accounts: HashSet<AccountId>,
    /// The transactions, in the order they happened: by date, then as they were entered.
    pub events: Vec<Event>,
    /// For a sale whose lots were chosen: by the sale's split, each lot it takes from, by the
    /// split that bought the lot, and how many shares.
    pub choices: HashMap<SplitId, Vec<(SplitId, i64)>>,
    /// Lots whose shares were bought before the transaction that brought them in, by the split
    /// that did: a position held from before the book began.
    pub acquired: HashMap<SplitId, Date>,
}
