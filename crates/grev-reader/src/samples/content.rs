//! What made-up receipts and invoices say: shops and suppliers that do not exist, what they
//! sell, and how each country writes dates, amounts and taxes.

use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::Random;
use super::page::{Align, Cell, Font, Page, Row};

/// The ways of writing a document the samples cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Locale {
    #[serde(rename = "en-US")]
    EnUs,
    #[serde(rename = "en-GB")]
    EnGb,
    #[serde(rename = "de-DE")]
    DeDe,
    #[serde(rename = "fr-FR")]
    FrFr,
}

impl Locale {
    pub const ALL: [Locale; 4] = [Locale::EnUs, Locale::EnGb, Locale::DeDe, Locale::FrFr];

    pub const fn tag(self) -> &'static str {
        match self {
            Locale::EnUs => "en-US",
            Locale::EnGb => "en-GB",
            Locale::DeDe => "de-DE",
            Locale::FrFr => "fr-FR",
        }
    }

    pub const fn currency(self) -> &'static str {
        match self {
            Locale::EnUs => "USD",
            Locale::EnGb => "GBP",
            Locale::DeDe | Locale::FrFr => "EUR",
        }
    }

    /// An amount in cents as the country writes it, without its currency.
    pub fn amount(self, cents: i64) -> String {
        let (group, decimal) = match self {
            Locale::EnUs | Locale::EnGb => (",", "."),
            Locale::DeDe => (".", ","),
            Locale::FrFr => ("\u{a0}", ","),
        };
        let sign = if cents < 0 { "-" } else { "" };
        let cents = cents.unsigned_abs();
        let whole = (cents / 100).to_string();
        let mut grouped = String::new();
        for (index, digit) in whole.chars().enumerate() {
            if index > 0 && (whole.len() - index).is_multiple_of(3) {
                grouped.push_str(group);
            }
            grouped.push(digit);
        }
        format!("{sign}{grouped}{decimal}{:02}", cents % 100)
    }

    /// An amount with its currency, as a total is printed.
    pub fn money(self, cents: i64) -> String {
        match self {
            Locale::EnUs => format!("${}", self.amount(cents)),
            Locale::EnGb => format!("£{}", self.amount(cents)),
            Locale::DeDe => format!("{} EUR", self.amount(cents)),
            Locale::FrFr => format!("{} €", self.amount(cents)),
        }
    }

    /// A date as a till prints it.
    pub fn date(self, date: Date) -> String {
        let (day, month, year) = (date.day(), date.month(), date.year());
        match self {
            Locale::EnUs => format!("{month:02}/{day:02}/{year}"),
            Locale::EnGb | Locale::FrFr => format!("{day:02}/{month:02}/{year}"),
            Locale::DeDe => format!("{day:02}.{month:02}.{year}"),
        }
    }

    /// A date as an invoice writes it, with the month's name.
    pub fn long_date(self, date: Date) -> String {
        const EN: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        const DE: [&str; 12] = [
            "Januar",
            "Februar",
            "März",
            "April",
            "Mai",
            "Juni",
            "Juli",
            "August",
            "September",
            "Oktober",
            "November",
            "Dezember",
        ];
        const FR: [&str; 12] = [
            "janvier",
            "février",
            "mars",
            "avril",
            "mai",
            "juin",
            "juillet",
            "août",
            "septembre",
            "octobre",
            "novembre",
            "décembre",
        ];
        let (day, month, year) = (date.day(), date.month() as usize - 1, date.year());
        match self {
            Locale::EnUs => format!("{} {day}, {year}", EN[month]),
            Locale::EnGb => format!("{day} {} {year}", EN[month]),
            Locale::DeDe => format!("{day}. {} {year}", DE[month]),
            Locale::FrFr => format!("{day} {} {year}", FR[month]),
        }
    }
}

/// A shop: its name, its address in two lines, and its VAT number where the country has one.
struct Shop {
    name: &'static str,
    street: &'static str,
    town: &'static str,
    vat: Option<&'static str>,
}

const fn shop(
    name: &'static str,
    street: &'static str,
    town: &'static str,
    vat: Option<&'static str>,
) -> Shop {
    Shop {
        name,
        street,
        town,
        vat,
    }
}

fn shops(locale: Locale) -> &'static [Shop] {
    const US: &[Shop] = &[
        shop(
            "Maple Street Market",
            "418 Maple Street",
            "Fairview, OH 45370",
            None,
        ),
        shop(
            "Sunrise Hardware",
            "22 Mill Road",
            "Glenwood, IA 51534",
            None,
        ),
        shop(
            "Blue Door Pharmacy",
            "9 Elm Avenue",
            "Riverton, WY 82501",
            None,
        ),
        shop(
            "Harbor Coffee Co.",
            "105 Wharf Street",
            "Port Ellis, ME 04011",
            None,
        ),
        shop(
            "Pine Valley Fuel",
            "Route 9 and Oak Lane",
            "Pine Valley, NY 12534",
            None,
        ),
        shop(
            "Riverside Books",
            "31 Front Street",
            "Milford, PA 18337",
            None,
        ),
    ];
    const GB: &[Shop] = &[
        shop(
            "Corner Grocer",
            "12 Mill Lane",
            "Ashford TN99 4QX",
            Some("GB 123 4567 89"),
        ),
        shop(
            "The Kettle Café",
            "3 Market Square",
            "Dunmore DN99 2AB",
            Some("GB 234 5678 90"),
        ),
        shop(
            "Harrow & Sons Hardware",
            "44 Station Road",
            "Kelby KB99 7LT",
            Some("GB 345 6789 01"),
        ),
        shop(
            "Greenleaf Pharmacy",
            "7 Church Street",
            "Westcombe WC99 1PP",
            Some("GB 456 7890 12"),
        ),
        shop(
            "Tidy Cars Ltd",
            "Unit 5, Brook Estate",
            "Halton HX99 3RD",
            Some("GB 567 8901 23"),
        ),
        shop(
            "Paperback Lane Books",
            "18 Bridge Street",
            "Ellford EF99 6JN",
            Some("GB 678 9012 34"),
        ),
    ];
    const DE: &[Shop] = &[
        shop(
            "Bäckerei Sonnenschein",
            "Lindenstraße 14",
            "34567 Talheim",
            Some("DE 123 456 789"),
        ),
        shop(
            "Markt am Eck",
            "Hauptstraße 3",
            "34568 Bergfeld",
            Some("DE 234 567 891"),
        ),
        shop(
            "Apotheke am Lindenplatz",
            "Lindenplatz 1",
            "34569 Auhausen",
            Some("DE 345 678 912"),
        ),
        shop(
            "Elektro Krüger GmbH",
            "Gewerbering 22",
            "34570 Neudorf",
            Some("DE 456 789 123"),
        ),
        shop(
            "Café Weißbrot",
            "Marktgasse 5",
            "34571 Steinach",
            Some("DE 567 891 234"),
        ),
        shop(
            "Buchhandlung Seitenweise",
            "Schulstraße 9",
            "34572 Wiesental",
            Some("DE 678 912 345"),
        ),
    ];
    const FR: &[Shop] = &[
        shop(
            "Boulangerie du Pont",
            "4 rue du Pont",
            "99100 Valbonne-sur-Lys",
            Some("FR 12 345678901"),
        ),
        shop(
            "Épicerie Lefèvre",
            "18 place de l'Église",
            "99200 Saint-Aubin",
            Some("FR 23 456789012"),
        ),
        shop(
            "Pharmacie des Tilleuls",
            "2 avenue des Tilleuls",
            "99300 Mirebois",
            Some("FR 34 567890123"),
        ),
        shop(
            "Café de la Gare",
            "1 place de la Gare",
            "99400 Pontrieu",
            Some("FR 45 678901234"),
        ),
        shop(
            "Quincaillerie Moreau SARL",
            "27 rue Haute",
            "99500 Lavaux",
            Some("FR 56 789012345"),
        ),
        shop(
            "Librairie La Page",
            "9 rue des Écoles",
            "99600 Beaulieu",
            Some("FR 67 890123456"),
        ),
    ];
    match locale {
        Locale::EnUs => US,
        Locale::EnGb => GB,
        Locale::DeDe => DE,
        Locale::FrFr => FR,
    }
}

fn suppliers(locale: Locale) -> &'static [Shop] {
    const US: &[Shop] = &[
        shop(
            "Northwind Power & Light",
            "1200 Commerce Drive",
            "Fairview, OH 45370",
            None,
        ),
        shop(
            "Clearline Telecom Inc.",
            "77 Signal Way",
            "Glenwood, IA 51534",
            None,
        ),
        shop(
            "Evergreen Lawn Services LLC",
            "5 Birch Court",
            "Riverton, WY 82501",
            None,
        ),
    ];
    const GB: &[Shop] = &[
        shop(
            "Bright Power Ltd",
            "4 Harbour Road",
            "Bristow BW99 0AA",
            Some("GB 987 6543 21"),
        ),
        shop(
            "Westfield Water plc",
            "Reservoir House",
            "Halton HX99 1WW",
            Some("GB 876 5432 10"),
        ),
        shop(
            "Swift Broadband Ltd",
            "2 Fibre Way",
            "Kelby KB99 4NN",
            Some("GB 765 4321 09"),
        ),
    ];
    const DE: &[Shop] = &[
        shop(
            "Stadtwerke Talheim GmbH",
            "Werkstraße 1",
            "34567 Talheim",
            Some("DE 987 654 321"),
        ),
        shop(
            "Funknetz Nord AG",
            "Antennenweg 8",
            "34580 Hafenstadt",
            Some("DE 876 543 219"),
        ),
        shop(
            "Gartenbau Ebert GmbH",
            "Am Feldrain 12",
            "34568 Bergfeld",
            Some("DE 765 432 198"),
        ),
    ];
    const FR: &[Shop] = &[
        shop(
            "Énergie du Val SAS",
            "10 rue de l'Usine",
            "99100 Valbonne-sur-Lys",
            Some("FR 98 765432109"),
        ),
        shop(
            "Télécom Azur SA",
            "5 boulevard des Ondes",
            "99700 Cap-Bleu",
            Some("FR 87 654321098"),
        ),
        shop(
            "Jardins Rousseau SARL",
            "3 chemin des Prés",
            "99200 Saint-Aubin",
            Some("FR 76 543210987"),
        ),
    ];
    match locale {
        Locale::EnUs => US,
        Locale::EnGb => GB,
        Locale::DeDe => DE,
        Locale::FrFr => FR,
    }
}

/// Things a shop sells, with a price range in cents.
fn goods(locale: Locale) -> &'static [(&'static str, (i64, i64))] {
    match locale {
        Locale::EnUs => &[
            ("Bananas", (59, 189)),
            ("Whole milk 1 gal", (329, 459)),
            ("Sourdough bread", (399, 649)),
            ("Coffee beans 12oz", (899, 1499)),
            ("Paper towels", (499, 1299)),
            ("Light bulbs 4pk", (699, 1499)),
            ("Cheddar cheese", (349, 699)),
            ("Orange juice", (299, 549)),
            ("Wood screws", (399, 899)),
            ("Ibuprofen 100ct", (599, 1199)),
        ],
        Locale::EnGb => &[
            ("Bananas", (45, 140)),
            ("Semi-skimmed milk 2l", (125, 185)),
            ("Sourdough loaf", (220, 380)),
            ("Ground coffee 227g", (299, 549)),
            ("Kitchen roll", (199, 449)),
            ("Light bulbs", (350, 899)),
            ("Mature cheddar", (250, 475)),
            ("Orange juice 1l", (120, 260)),
            ("Wood screws", (299, 699)),
            ("Paracetamol 16", (49, 199)),
        ],
        Locale::DeDe => &[
            ("Bananen", (99, 229)),
            ("Vollmilch 1l", (109, 159)),
            ("Roggenbrot", (259, 429)),
            ("Kaffeebohnen 500g", (599, 1299)),
            ("Küchenrolle", (199, 449)),
            ("Glühbirne", (249, 699)),
            ("Gouda am Stück", (229, 499)),
            ("Orangensaft", (139, 299)),
            ("Holzschrauben", (299, 799)),
            ("Brötchen", (35, 65)),
        ],
        Locale::FrFr => &[
            ("Bananes", (119, 249)),
            ("Lait demi-écrémé", (95, 145)),
            ("Baguette tradition", (110, 145)),
            ("Café en grains", (599, 1299)),
            ("Essuie-tout", (199, 449)),
            ("Ampoule LED", (299, 799)),
            ("Comté 200g", (349, 699)),
            ("Jus d'orange", (169, 329)),
            ("Vis à bois", (299, 799)),
            ("Croissant", (95, 140)),
        ],
    }
}

/// What a supplier bills for, with a price range in cents.
fn services(locale: Locale) -> &'static [(&'static str, (i64, i64))] {
    match locale {
        Locale::EnUs | Locale::EnGb => &[
            ("Standing charge", (900, 2500)),
            ("Energy used", (4000, 18000)),
            ("Monthly plan", (2500, 6500)),
            ("Line rental", (1500, 2500)),
            ("Garden maintenance", (6000, 24000)),
            ("Call-out fee", (3500, 7500)),
        ],
        Locale::DeDe => &[
            ("Grundpreis", (900, 2500)),
            ("Arbeitspreis Strom", (4000, 18000)),
            ("Monatlicher Tarif", (2500, 6500)),
            ("Anschlussgebühr", (1500, 2500)),
            ("Gartenpflege", (6000, 24000)),
            ("Anfahrtspauschale", (3500, 7500)),
        ],
        Locale::FrFr => &[
            ("Abonnement", (900, 2500)),
            ("Consommation", (4000, 18000)),
            ("Forfait mensuel", (2500, 6500)),
            ("Frais de ligne", (1500, 2500)),
            ("Entretien du jardin", (6000, 24000)),
            ("Déplacement", (3500, 7500)),
        ],
    }
}

fn people(locale: Locale) -> &'static [(&'static str, &'static str)] {
    match locale {
        Locale::EnUs => &[
            ("Sam Taylor", "9 Elm Close, Fairview, OH 45370"),
            ("Jordan Lee", "52 Cedar Lane, Glenwood, IA 51534"),
        ],
        Locale::EnGb => &[
            ("Sam Taylor", "9 Elm Close, Ashford TN99 2XY"),
            ("Alex Morgan", "21 Rose Terrace, Kelby KB99 5RT"),
        ],
        Locale::DeDe => &[
            ("Jana Weber", "Ahornweg 4, 34567 Talheim"),
            ("Lukas Brandt", "Birkenallee 17, 34568 Bergfeld"),
        ],
        Locale::FrFr => &[
            (
                "Camille Martin",
                "6 allée des Saules, 99100 Valbonne-sur-Lys",
            ),
            ("Hugo Petit", "14 rue Neuve, 99200 Saint-Aubin"),
        ],
    }
}

/// What a document says that the trial checks text recognition against.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Facts {
    pub supplier: String,
    /// The date, as YYYY-MM-DD, and as printed.
    pub date: String,
    pub date_text: String,
    /// The total, in the currency's units with a decimal point, and as printed.
    pub total: String,
    pub total_text: String,
    pub currency: String,
    /// The invoice or receipt number, as printed.
    pub number: Option<String>,
}

fn pick<'a, T>(random: &mut Random, items: &'a [T]) -> &'a T {
    &items[random.below(items.len() as u64) as usize]
}

fn date(random: &mut Random) -> Date {
    let start = jiff::civil::date(2025, 1, 1);
    start
        .checked_add(random.between(0, 668).days())
        .unwrap_or(start)
}

fn decimal(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

/// Tax in cents on `gross` cents that already include it at `rate` percent, rounded to the cent.
fn tax_within(gross: i64, rate: i64) -> i64 {
    (gross * rate * 2 + (100 + rate)) / (2 * (100 + rate))
}

/// What a made-up receipt must say, for one matched to a book: who it is from, when, and its
/// total in cents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub supplier: String,
    pub date: Date,
    pub total: i64,
}

/// A sales tax rate in tenths of a percent, and the subtotal before it, that come to `total`.
fn before_tax(total: i64, random: &mut Random) -> (i64, i64) {
    let first = random.between(40, 95);
    for rate in (first..=95).chain(40..first) {
        let guess = total * 1000 / (1000 + rate);
        for subtotal in (guess - 2).max(1)..=guess + 2 {
            if subtotal + (subtotal * rate + 500) / 1000 == total {
                return (rate, subtotal);
            }
        }
    }
    (0, total)
}

/// Goods whose prices come to `subtotal`: a few at their usual prices, and a last one for what
/// is left.
fn goods_for(
    goods: &'static [(&'static str, (i64, i64))],
    random: &mut Random,
    subtotal: i64,
) -> Vec<(&'static str, i64, i64)> {
    let mut bought = Vec::new();
    let mut left = subtotal;
    for _ in 1..random.between(1, 4) {
        let (name, (low, high)) = *pick(random, goods);
        let price = random.between(low, high);
        if price >= left {
            break;
        }
        bought.push((name, 1, price));
        left -= price;
    }
    let (name, _) = *pick(random, goods);
    bought.push((name, 1, left));
    bought
}

/// A till receipt, printed `width` points wide in `font`: made up, or saying what is `wanted`.
pub fn receipt(
    locale: Locale,
    random: &mut Random,
    width: f32,
    thermal: bool,
    wanted: Option<&Wanted>,
) -> (Page, Facts) {
    let (regular, bold) = if thermal {
        (Font::Mono, Font::MonoBold)
    } else {
        (Font::Regular, Font::Bold)
    };
    let size = 9.0;
    let margin = 12.0;
    let (left, right, centre) = (margin, width - margin, width / 2.0);
    let shop = pick(random, shops(locale));
    let name = wanted.map_or(shop.name, |wanted| wanted.supplier.as_str());
    let when = date(random);
    let when = wanted.map_or(when, |wanted| wanted.date);
    let time = format!("{:02}:{:02}", random.between(8, 20), random.between(0, 59));
    let number = format!("{}", random.between(1000, 9999));

    let mut page = Page::new(width);
    page.row(Row::single(Cell::new(
        name,
        centre,
        Align::Centre,
        bold,
        13.0,
    )));
    page.row(Row::single(Cell::new(
        shop.street,
        centre,
        Align::Centre,
        regular,
        size,
    )));
    page.row(Row::single(Cell::new(
        shop.town,
        centre,
        Align::Centre,
        regular,
        size,
    )));
    if let Some(vat) = shop.vat {
        let label = match locale {
            Locale::EnUs | Locale::EnGb => "VAT No.",
            Locale::DeDe => "USt-IdNr.",
            Locale::FrFr => "N° TVA",
        };
        page.row(Row::single(Cell::new(
            &format!("{label} {vat}"),
            centre,
            Align::Centre,
            regular,
            size,
        )));
    }
    page.gap(6.0);
    let date_text = locale.date(when);
    let till = match locale {
        Locale::EnUs | Locale::EnGb => "Till",
        Locale::DeDe => "Kasse",
        Locale::FrFr => "Caisse",
    };
    page.row(Row::pair(
        Cell::new(
            &format!("{date_text} {time}"),
            left,
            Align::Left,
            regular,
            size,
        ),
        Cell::new(
            &format!("{till} {}", random.between(1, 6)),
            right,
            Align::Right,
            regular,
            size,
        ),
    ));
    let receipt_word = match locale {
        Locale::EnUs | Locale::EnGb => "Receipt",
        Locale::DeDe => "Beleg-Nr.",
        Locale::FrFr => "Ticket n°",
    };
    let number_text = format!("{receipt_word} {number}");
    page.row(Row::single(Cell::new(
        &number_text,
        left,
        Align::Left,
        regular,
        size,
    )));
    page.rule();

    // What was bought: each line's name, how many, and the price of one.
    let goods = goods(locale);
    let mut bought = Vec::new();
    let mut wanted_rate = None;
    match wanted {
        None => {
            for _ in 0..random.between(2, 7) {
                let (name, (low, high)) = *pick(random, goods);
                let price = random.between(low, high);
                let quantity = if random.below(4) == 0 {
                    random.between(2, 4)
                } else {
                    1
                };
                bought.push((name, quantity, price));
            }
        }
        Some(wanted) => {
            let subtotal = if locale == Locale::EnUs {
                let (rate, subtotal) = before_tax(wanted.total, random);
                wanted_rate = Some(rate);
                subtotal
            } else {
                wanted.total
            };
            bought = goods_for(goods, random, subtotal);
        }
    }
    let mut subtotal = 0;
    for (name, quantity, price) in bought {
        let amount = price * quantity;
        subtotal += amount;
        page.row(Row::pair(
            Cell::new(name, left, Align::Left, regular, size),
            Cell::new(&locale.amount(amount), right, Align::Right, regular, size),
        ));
        if quantity > 1 {
            page.row(Row::single(Cell::new(
                &format!("  {quantity} x {}", locale.amount(price)),
                left,
                Align::Left,
                regular,
                size,
            )));
        }
    }
    page.rule();

    let total = match locale {
        Locale::EnUs => {
            let rate_tenths = wanted_rate.unwrap_or_else(|| random.between(40, 95));
            let tax = (subtotal * rate_tenths + 500) / 1000;
            page.row(Row::pair(
                Cell::new("Subtotal", left, Align::Left, regular, size),
                Cell::new(&locale.amount(subtotal), right, Align::Right, regular, size),
            ));
            page.row(Row::pair(
                Cell::new(
                    &format!("Sales tax {}.{}%", rate_tenths / 10, rate_tenths % 10),
                    left,
                    Align::Left,
                    regular,
                    size,
                ),
                Cell::new(&locale.amount(tax), right, Align::Right, regular, size),
            ));
            subtotal + tax
        }
        _ => subtotal,
    };
    let total_word = match locale {
        Locale::EnUs | Locale::EnGb => "TOTAL",
        Locale::DeDe => "SUMME",
        Locale::FrFr => "TOTAL TTC",
    };
    let total_text = locale.money(total);
    page.row(Row::pair(
        Cell::new(total_word, left, Align::Left, bold, 11.0),
        Cell::new(&total_text, right, Align::Right, bold, 11.0),
    ));
    let paid = match locale {
        Locale::EnUs => pick(random, &["VISA", "Mastercard", "Cash"]).to_string(),
        Locale::EnGb => pick(random, &["Card", "Contactless", "Cash"]).to_string(),
        Locale::DeDe => pick(random, &["EC-Karte", "Bar", "Kreditkarte"]).to_string(),
        Locale::FrFr => pick(random, &["CB", "Espèces", "Sans contact"]).to_string(),
    };
    page.row(Row::pair(
        Cell::new(&paid, left, Align::Left, regular, size),
        Cell::new(&locale.amount(total), right, Align::Right, regular, size),
    ));
    if locale != Locale::EnUs {
        let rate = match locale {
            Locale::DeDe => *pick(random, &[19, 7]),
            Locale::FrFr => *pick(random, &[20, 5]),
            _ => 20,
        };
        let tax = tax_within(total, rate);
        let label = match locale {
            Locale::EnGb => format!("VAT {rate}% included"),
            Locale::DeDe => format!("MwSt {rate}%"),
            _ => format!("TVA {rate}%"),
        };
        page.gap(4.0);
        page.row(Row::pair(
            Cell::new(&label, left, Align::Left, regular, size),
            Cell::new(&locale.amount(tax), right, Align::Right, regular, size),
        ));
    }
    page.gap(6.0);
    let thanks = match locale {
        Locale::EnUs => "Thank you!",
        Locale::EnGb => "Thank you for shopping with us",
        Locale::DeDe => "Vielen Dank für Ihren Einkauf!",
        Locale::FrFr => "Merci de votre visite !",
    };
    page.row(Row::single(Cell::new(
        thanks,
        centre,
        Align::Centre,
        regular,
        size,
    )));

    let facts = Facts {
        supplier: name.to_owned(),
        date: when.to_string(),
        date_text,
        total: decimal(total),
        total_text,
        currency: locale.currency().to_owned(),
        number: Some(number),
    };
    (page, facts)
}

/// What an invoice bills, as data, so that it can be written as an e-invoice too.
#[derive(Clone, Debug)]
pub struct Billing {
    pub number: String,
    pub issued: Date,
    pub due: Date,
    pub currency: &'static str,
    /// The seller's country, as its ISO code.
    pub country: &'static str,
    pub seller: &'static str,
    pub seller_street: &'static str,
    pub seller_town: &'static str,
    pub seller_vat: Option<&'static str>,
    pub buyer: &'static str,
    /// Each line's description, quantity and unit price in cents.
    pub lines: Vec<(&'static str, i64, i64)>,
    pub net: i64,
    /// The tax rate as a percentage, and the tax in cents.
    pub rate: i64,
    pub tax: i64,
    pub total: i64,
    pub iban: Option<String>,
}

/// An IBAN for a made-up account: its check digits are right, but no bank has its bank code.
fn iban(country: &str, account: &str) -> String {
    let mut remainder: u32 = 0;
    for ch in account.chars().chain(country.chars()).chain("00".chars()) {
        let value = ch.to_digit(36).unwrap_or(0);
        for digit in value.to_string().chars() {
            remainder = (remainder * 10 + digit.to_digit(10).unwrap_or(0)) % 97;
        }
    }
    format!("{country}{:02}{account}", 98 - remainder)
}

/// An IBAN as it is printed, in groups of four.
fn spaced(iban: &str) -> String {
    iban.as_bytes()
        .chunks(4)
        .map(|chunk| String::from_utf8_lossy(chunk).into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

/// An invoice on an A4 page.
pub fn invoice(locale: Locale, random: &mut Random) -> (Page, Facts, Billing) {
    let (width, margin) = (595.0, 56.0);
    let (left, right) = (margin, width - margin);
    let (regular, bold, size) = (Font::Regular, Font::Bold, 10.0);
    let supplier = pick(random, suppliers(locale));
    let (customer, address) = *pick(random, people(locale));
    let issued = date(random);
    let due = issued.checked_add(30.days()).unwrap_or(issued);
    let number = match locale {
        Locale::EnUs | Locale::EnGb => {
            format!("INV-{}-{:04}", issued.year(), random.between(1, 9999))
        }
        Locale::DeDe => format!("RE-{}-{:04}", issued.year(), random.between(1, 9999)),
        Locale::FrFr => format!("F-{}-{:04}", issued.year(), random.between(1, 9999)),
    };
    let words = match locale {
        Locale::EnUs | Locale::EnGb => [
            "INVOICE",
            "Invoice no.",
            "Date",
            "Due",
            "Bill to",
            "Description",
            "Qty",
            "Unit price",
            "Amount",
            "Net",
            "Total due",
        ],
        Locale::DeDe => [
            "RECHNUNG",
            "Rechnungsnummer",
            "Rechnungsdatum",
            "Fällig am",
            "Rechnung an",
            "Beschreibung",
            "Menge",
            "Einzelpreis",
            "Betrag",
            "Netto",
            "Gesamtbetrag",
        ],
        Locale::FrFr => [
            "FACTURE",
            "N° de facture",
            "Date",
            "Échéance",
            "Facturé à",
            "Désignation",
            "Qté",
            "Prix unitaire",
            "Montant",
            "Total HT",
            "Net à payer",
        ],
    };

    let mut page = Page::new(width);
    page.top_margin(60.0);
    page.row(Row::pair(
        Cell::new(supplier.name, left, Align::Left, bold, 15.0),
        Cell::new(words[0], right, Align::Right, bold, 18.0),
    ));
    page.row(Row::pair(
        Cell::new(supplier.street, left, Align::Left, regular, size),
        Cell::new(
            &format!("{} {number}", words[1]),
            right,
            Align::Right,
            regular,
            size,
        ),
    ));
    let issued_text = locale.long_date(issued);
    page.row(Row::pair(
        Cell::new(supplier.town, left, Align::Left, regular, size),
        Cell::new(
            &format!("{} {issued_text}", words[2]),
            right,
            Align::Right,
            regular,
            size,
        ),
    ));
    let vat_label = match locale {
        Locale::EnUs => "Tax ID",
        Locale::EnGb => "VAT No.",
        Locale::DeDe => "USt-IdNr.",
        Locale::FrFr => "N° TVA",
    };
    let vat = supplier.vat.unwrap_or("12-3456789");
    page.row(Row::pair(
        Cell::new(
            &format!("{vat_label} {vat}"),
            left,
            Align::Left,
            regular,
            size,
        ),
        Cell::new(
            &format!("{} {}", words[3], locale.long_date(due)),
            right,
            Align::Right,
            regular,
            size,
        ),
    ));
    page.gap(24.0);
    page.row(Row::single(Cell::new(
        &format!("{}: {customer}, {address}", words[4]),
        left,
        Align::Left,
        regular,
        size,
    )));
    page.gap(24.0);
    let (quantity_at, unit_at) = (right - 170.0, right - 85.0);
    page.row(Row::new(vec![
        Cell::new(words[5], left, Align::Left, bold, size),
        Cell::new(words[6], quantity_at, Align::Right, bold, size),
        Cell::new(words[7], unit_at, Align::Right, bold, size),
        Cell::new(words[8], right, Align::Right, bold, size),
    ]));
    page.rule();
    let mut net = 0;
    let mut billed = Vec::new();
    let services = services(locale);
    for _ in 0..random.between(1, 4) {
        let (name, (low, high)) = *pick(random, services);
        let unit = random.between(low, high);
        let quantity = random.between(1, 3);
        net += unit * quantity;
        billed.push((name, quantity, unit));
        page.row(Row::new(vec![
            Cell::new(name, left, Align::Left, regular, size),
            Cell::new(
                &quantity.to_string(),
                quantity_at,
                Align::Right,
                regular,
                size,
            ),
            Cell::new(&locale.amount(unit), unit_at, Align::Right, regular, size),
            Cell::new(
                &locale.amount(unit * quantity),
                right,
                Align::Right,
                regular,
                size,
            ),
        ]));
    }
    page.rule();
    let (tax_label, rate) = match locale {
        Locale::EnUs => ("Sales tax 6%", 6),
        Locale::EnGb => ("VAT 20%", 20),
        Locale::DeDe => ("USt 19 %", 19),
        Locale::FrFr => ("TVA 20 %", 20),
    };
    let tax = (net * rate + 50) / 100;
    let total = net + tax;
    let total_text = locale.money(total);
    let labels_at = unit_at;
    page.row(Row::pair(
        Cell::new(words[9], labels_at, Align::Right, regular, size),
        Cell::new(&locale.amount(net), right, Align::Right, regular, size),
    ));
    page.row(Row::pair(
        Cell::new(tax_label, labels_at, Align::Right, regular, size),
        Cell::new(&locale.amount(tax), right, Align::Right, regular, size),
    ));
    page.row(Row::pair(
        Cell::new(words[10], labels_at, Align::Right, bold, 12.0),
        Cell::new(&total_text, right, Align::Right, bold, 12.0),
    ));
    page.gap(30.0);
    // Each country's account numbers, under a bank code no bank has.
    let account = format!("{:010}", random.between(0, 9_999_999_999));
    let branch = random.between(0, 99_999);
    let iban = match locale {
        Locale::EnUs => None,
        Locale::EnGb => Some(iban(
            "GB",
            &format!("QQQQ99{:04}{}", branch % 10_000, &account[2..]),
        )),
        Locale::DeDe => Some(iban("DE", &format!("99{:06}{account}", branch))),
        Locale::FrFr => Some(iban(
            "FR",
            &format!("99999{branch:05}{account}0{:02}", branch % 97),
        )),
    };
    let due_text = locale.long_date(due);
    let pay = match (locale, &iban) {
        (Locale::EnUs, _) | (_, None) => format!("Please pay by {due_text} quoting {number}."),
        (Locale::EnGb, Some(iban)) => {
            format!(
                "Please pay {} by {due_text} quoting {number}.",
                spaced(iban)
            )
        }
        (Locale::DeDe, Some(iban)) => format!(
            "Bitte überweisen Sie bis {due_text} auf {} mit {number}.",
            spaced(iban)
        ),
        (Locale::FrFr, Some(iban)) => format!(
            "À régler avant le {due_text} sur {} en rappelant {number}.",
            spaced(iban)
        ),
    };
    page.row(Row::single(Cell::new(
        &pay,
        left,
        Align::Left,
        regular,
        size,
    )));

    let billing = Billing {
        number: number.clone(),
        issued,
        due,
        currency: locale.currency(),
        country: match locale {
            Locale::EnUs => "US",
            Locale::EnGb => "GB",
            Locale::DeDe => "DE",
            Locale::FrFr => "FR",
        },
        seller: supplier.name,
        seller_street: supplier.street,
        seller_town: supplier.town,
        seller_vat: supplier.vat,
        buyer: customer,
        lines: billed,
        net,
        rate,
        tax,
        total,
        iban,
    };
    let facts = Facts {
        supplier: supplier.name.to_owned(),
        date: issued.to_string(),
        date_text: issued_text,
        total: decimal(total),
        total_text,
        currency: locale.currency().to_owned(),
        number: Some(number),
    };
    (page, facts, billing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_and_dates_are_written_as_each_country_writes_them() {
        assert_eq!(Locale::EnUs.amount(123_456), "1,234.56");
        assert_eq!(Locale::DeDe.amount(123_456), "1.234,56");
        assert_eq!(Locale::FrFr.amount(123_456), "1\u{a0}234,56");
        assert_eq!(Locale::EnGb.money(8412), "£84.12");
        assert_eq!(Locale::FrFr.money(8412), "84,12 €");
        let day = jiff::civil::date(2026, 11, 8);
        assert_eq!(Locale::EnUs.date(day), "11/08/2026");
        assert_eq!(Locale::DeDe.date(day), "08.11.2026");
        assert_eq!(Locale::DeDe.long_date(day), "8. November 2026");
        assert_eq!(Locale::FrFr.long_date(day), "8 novembre 2026");
    }

    #[test]
    fn made_up_ibans_pass_the_check() {
        assert_eq!(iban("DE", "990123450001234567"), "DE85990123450001234567");
        assert_eq!(iban("NL", "QQQQ0123456789"), "NL61QQQQ0123456789");
        assert_eq!(
            spaced("DE85990123450001234567"),
            "DE85 9901 2345 0001 2345 67"
        );
    }

    #[test]
    fn tax_included_in_a_total_is_rounded_to_the_cent() {
        // 20% VAT within £96.40 is £16.07 (96.40 / 1.2 = 80.33).
        assert_eq!(tax_within(9640, 20), 1607);
        assert_eq!(tax_within(775, 19), 124);
    }
}
