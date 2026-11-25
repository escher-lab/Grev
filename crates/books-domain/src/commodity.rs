//! Commodities: the things an account can hold.
//!
//! A currency, a share, a fund unit and a loyalty point are all commodities. Treating them
//! alike is what lets one ledger hold a bank account, a brokerage account and a foreign
//! currency account without special cases.

use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::amount::Scale;
use crate::error::ErrorCode;
use crate::id::CommodityId;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommodityKind {
    Currency,
    Security,
    Other,
}

impl CommodityKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            CommodityKind::Currency => "currency",
            CommodityKind::Security => "security",
            CommodityKind::Other => "other",
        }
    }
}

impl FromStr for CommodityKind {
    type Err = CommodityError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "currency" => Ok(CommodityKind::Currency),
            "security" => Ok(CommodityKind::Security),
            "other" => Ok(CommodityKind::Other),
            _ => Err(CommodityError::UnknownKind {
                text: text.to_owned(),
            }),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Commodity {
    pub id: CommodityId,
    pub kind: CommodityKind,
    /// The short symbol people recognise it by: `USD`, `VWRL`, `BTC`.
    pub code: String,
    pub name: String,
    pub scale: Scale,
    /// Where a security is listed, as GnuCash names it: `NYSE`, `LSE`, `FUND`. Empty for a
    /// currency. A code is unique among its kind on one exchange, so two exchanges can list
    /// the same symbol.
    pub exchange: String,
    /// How else it is known, and how its prices are found. Empty for a currency.
    pub listing: Listing,
}

/// How a security is known beyond its code, and how its prices are found.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Listing {
    /// An ISIN, a CUSIP or another identifier.
    pub identifier: String,
    /// Its symbol at the price service, such as `NWT.US`. Empty when it is worked out from
    /// the code and the exchange.
    pub quote_symbol: String,
    /// The currency the price service quotes it in, such as `GBX` for pence, where the
    /// service says.
    pub quote_currency: String,
    /// Whether its prices are fetched.
    pub fetch: bool,
}

impl Commodity {
    pub const MAX_CODE_LENGTH: usize = 32;
    pub const MAX_EXCHANGE_LENGTH: usize = 64;

    pub fn new(
        id: CommodityId,
        kind: CommodityKind,
        code: impl Into<String>,
        name: impl Into<String>,
        scale: Scale,
    ) -> Result<Self, CommodityError> {
        let code = code.into();
        Self::validate_code(&code)?;
        Ok(Self {
            id,
            kind,
            code,
            name: name.into(),
            scale,
            exchange: String::new(),
            listing: Listing::default(),
        })
    }

    /// The same commodity, listed on `exchange`.
    pub fn listed_on(mut self, exchange: impl Into<String>) -> Result<Self, CommodityError> {
        let exchange = exchange.into();
        Self::validate_exchange(&exchange)?;
        self.exchange = exchange;
        Ok(self)
    }

    /// An exchange's name may be empty, and holds no line breaks or other control characters
    /// and no space at either end.
    pub fn validate_exchange(exchange: &str) -> Result<(), CommodityError> {
        let tidy = exchange == exchange.trim() && !exchange.chars().any(char::is_control);
        if !tidy || exchange.chars().count() > Self::MAX_EXCHANGE_LENGTH {
            return Err(CommodityError::InvalidExchange {
                exchange: exchange.to_owned(),
            });
        }
        Ok(())
    }

    pub fn validate_code(code: &str) -> Result<(), CommodityError> {
        let length = code.chars().count();
        let well_formed = code.chars().all(|c| !c.is_whitespace() && !c.is_control());
        if length == 0 || length > Self::MAX_CODE_LENGTH || !well_formed {
            return Err(CommodityError::InvalidCode {
                code: code.to_owned(),
            });
        }
        Ok(())
    }
}

/// A currency the engine knows without being told: its ISO 4217 code, an English name
/// and its number of decimal places.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KnownCurrency {
    pub code: &'static str,
    pub name: &'static str,
    pub places: u8,
}

impl KnownCurrency {
    pub fn scale(&self) -> Scale {
        Scale::new(self.places).expect("built-in currencies have a valid scale")
    }
}

/// Looks up a built-in currency by its ISO 4217 code, ignoring case.
pub fn known_currency(code: &str) -> Option<&'static KnownCurrency> {
    KNOWN_CURRENCIES
        .iter()
        .find(|currency| currency.code.eq_ignore_ascii_case(code))
}

/// A starter set, in code order. The full ISO 4217 list will arrive as a data pack; this
/// is enough to open a book in most places. Names are an English fallback: the interface
/// shows the reader's own name for each currency.
pub const KNOWN_CURRENCIES: &[KnownCurrency] = &[
    KnownCurrency {
        code: "AED",
        name: "UAE dirham",
        places: 2,
    },
    KnownCurrency {
        code: "ARS",
        name: "Argentine peso",
        places: 2,
    },
    KnownCurrency {
        code: "AUD",
        name: "Australian dollar",
        places: 2,
    },
    KnownCurrency {
        code: "BGN",
        name: "Bulgarian lev",
        places: 2,
    },
    KnownCurrency {
        code: "BHD",
        name: "Bahraini dinar",
        places: 3,
    },
    KnownCurrency {
        code: "BRL",
        name: "Brazilian real",
        places: 2,
    },
    KnownCurrency {
        code: "CAD",
        name: "Canadian dollar",
        places: 2,
    },
    KnownCurrency {
        code: "CHF",
        name: "Swiss franc",
        places: 2,
    },
    KnownCurrency {
        code: "CLP",
        name: "Chilean peso",
        places: 0,
    },
    KnownCurrency {
        code: "CNY",
        name: "Chinese yuan",
        places: 2,
    },
    KnownCurrency {
        code: "COP",
        name: "Colombian peso",
        places: 2,
    },
    KnownCurrency {
        code: "CZK",
        name: "Czech koruna",
        places: 2,
    },
    KnownCurrency {
        code: "DKK",
        name: "Danish krone",
        places: 2,
    },
    KnownCurrency {
        code: "EGP",
        name: "Egyptian pound",
        places: 2,
    },
    KnownCurrency {
        code: "EUR",
        name: "Euro",
        places: 2,
    },
    KnownCurrency {
        code: "GBP",
        name: "Pound sterling",
        places: 2,
    },
    KnownCurrency {
        code: "HKD",
        name: "Hong Kong dollar",
        places: 2,
    },
    KnownCurrency {
        code: "HUF",
        name: "Hungarian forint",
        places: 2,
    },
    KnownCurrency {
        code: "IDR",
        name: "Indonesian rupiah",
        places: 2,
    },
    KnownCurrency {
        code: "ILS",
        name: "Israeli new shekel",
        places: 2,
    },
    KnownCurrency {
        code: "INR",
        name: "Indian rupee",
        places: 2,
    },
    KnownCurrency {
        code: "ISK",
        name: "Icelandic króna",
        places: 0,
    },
    KnownCurrency {
        code: "JPY",
        name: "Japanese yen",
        places: 0,
    },
    KnownCurrency {
        code: "KES",
        name: "Kenyan shilling",
        places: 2,
    },
    KnownCurrency {
        code: "KRW",
        name: "South Korean won",
        places: 0,
    },
    KnownCurrency {
        code: "KWD",
        name: "Kuwaiti dinar",
        places: 3,
    },
    KnownCurrency {
        code: "MXN",
        name: "Mexican peso",
        places: 2,
    },
    KnownCurrency {
        code: "MYR",
        name: "Malaysian ringgit",
        places: 2,
    },
    KnownCurrency {
        code: "NGN",
        name: "Nigerian naira",
        places: 2,
    },
    KnownCurrency {
        code: "NOK",
        name: "Norwegian krone",
        places: 2,
    },
    KnownCurrency {
        code: "NZD",
        name: "New Zealand dollar",
        places: 2,
    },
    KnownCurrency {
        code: "PHP",
        name: "Philippine peso",
        places: 2,
    },
    KnownCurrency {
        code: "PLN",
        name: "Polish złoty",
        places: 2,
    },
    KnownCurrency {
        code: "RON",
        name: "Romanian leu",
        places: 2,
    },
    KnownCurrency {
        code: "SAR",
        name: "Saudi riyal",
        places: 2,
    },
    KnownCurrency {
        code: "SEK",
        name: "Swedish krona",
        places: 2,
    },
    KnownCurrency {
        code: "SGD",
        name: "Singapore dollar",
        places: 2,
    },
    KnownCurrency {
        code: "THB",
        name: "Thai baht",
        places: 2,
    },
    KnownCurrency {
        code: "TRY",
        name: "Turkish lira",
        places: 2,
    },
    KnownCurrency {
        code: "TWD",
        name: "New Taiwan dollar",
        places: 2,
    },
    KnownCurrency {
        code: "UAH",
        name: "Ukrainian hryvnia",
        places: 2,
    },
    KnownCurrency {
        code: "USD",
        name: "US dollar",
        places: 2,
    },
    KnownCurrency {
        code: "VND",
        name: "Vietnamese đồng",
        places: 0,
    },
    KnownCurrency {
        code: "ZAR",
        name: "South African rand",
        places: 2,
    },
];

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CommodityError {
    #[error(
        "`{code}` is not a usable commodity code: it needs 1 to {} characters and no spaces",
        Commodity::MAX_CODE_LENGTH
    )]
    InvalidCode { code: String },
    #[error("`{text}` is not a kind of commodity")]
    UnknownKind { text: String },
    #[error(
        "`{exchange}` is not a usable exchange: it needs at most {} characters, no line breaks and no space at either end",
        Commodity::MAX_EXCHANGE_LENGTH
    )]
    InvalidExchange { exchange: String },
}

impl ErrorCode for CommodityError {
    fn code(&self) -> &'static str {
        match self {
            CommodityError::InvalidCode { .. } => "commodity.invalid_code",
            CommodityError::UnknownKind { .. } => "commodity.unknown_kind",
            CommodityError::InvalidExchange { .. } => "commodity.invalid_exchange",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_currencies_are_sorted_unique_and_valid() {
        for pair in KNOWN_CURRENCIES.windows(2) {
            assert!(
                pair[0].code < pair[1].code,
                "{} must sort before {}",
                pair[0].code,
                pair[1].code
            );
        }
        for currency in KNOWN_CURRENCIES {
            assert!(Commodity::validate_code(currency.code).is_ok());
            assert!(Scale::new(currency.places).is_ok());
            assert_eq!(currency.code.len(), 3);
        }
    }

    #[test]
    fn looks_up_a_currency_whatever_its_case() {
        assert_eq!(known_currency("jpy").map(|c| c.places), Some(0));
        assert_eq!(known_currency("KWD").map(|c| c.places), Some(3));
        assert_eq!(known_currency("XXX"), None);
    }

    #[test]
    fn refuses_codes_that_are_empty_spaced_or_too_long() {
        for code in ["", "U S", "USD\n", &"A".repeat(33)] {
            assert!(Commodity::validate_code(code).is_err(), "{code:?}");
        }
        assert!(Commodity::validate_code("BRK.B").is_ok());
    }

    #[test]
    fn a_security_can_be_listed_on_an_exchange_with_a_tidy_name() {
        let id = CommodityId::from_uuid(uuid::Uuid::from_u128(1));
        let share = Commodity::new(id, CommodityKind::Security, "NWT", "Northwind", Scale::ZERO)
            .unwrap()
            .listed_on("NYSE")
            .unwrap();
        assert_eq!(share.exchange, "NYSE");
        assert!(Commodity::validate_exchange("").is_ok());
        assert!(Commodity::validate_exchange("Mutual funds").is_ok());
        for bad in [" NYSE", "NYSE ", "NY\nSE", &"X".repeat(65)] {
            assert!(Commodity::validate_exchange(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn kind_names_round_trip() {
        for kind in [
            CommodityKind::Currency,
            CommodityKind::Security,
            CommodityKind::Other,
        ] {
            assert_eq!(kind.as_str().parse::<CommodityKind>(), Ok(kind));
        }
        assert!("coin".parse::<CommodityKind>().is_err());
    }
}
