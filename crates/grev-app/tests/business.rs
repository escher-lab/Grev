//! The business's details, contacts, terms, tax codes and series, driven the way the interface
//! drives them. Every name and figure here is made up.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    BusinessDetailsInput, Command, CommandResult, ContactInput, ContactRef, ContactRole,
    ContactsQuery, DocumentFormat, EditContact, InstallTaxPack, SaveSeries, SaveTaxCode,
    SaveTaxRate, SaveTerms, SeriesInput, SeriesKind, TaxCodeInput, TaxCodesQuery, TaxRateChange,
    TaxRateFileInput, TaxRateInput, TaxRateValueInput, TaxRef, TermsInput, TermsKindView,
};
use grev_app::{App, AppError, Environment, Identity, NewBook};
use grev_domain::ErrorCode;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use uuid::Uuid;

#[derive(Default)]
struct TestEnvironment {
    ticks: AtomicU64,
}

impl Environment for TestEnvironment {
    fn now(&self) -> Timestamp {
        let tick = self.ticks.fetch_add(1, Ordering::Relaxed) + 1;
        // 2027-01-15, give or take the ticks.
        Timestamp::from_second(1_800_000_000 + tick as i64).unwrap()
    }

    fn new_uuid(&self) -> Uuid {
        Uuid::from_u128(u128::from(self.ticks.fetch_add(1, Ordering::Relaxed) + 1))
    }

    fn time_zone(&self) -> TimeZone {
        TimeZone::UTC
    }
}

fn book() -> App {
    let new = NewBook {
        name: "Studio".into(),
        currency: "USD".into(),
        chart: Some("household".to_owned()),
    };
    let identity = Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    };
    App::in_memory(&new, identity, Box::<TestEnvironment>::default()).unwrap()
}

fn details(name: &str) -> BusinessDetailsInput {
    BusinessDetailsInput {
        name: name.into(),
        receivable: "Assets:Accounts receivable".into(),
        payable: "Liabilities:Accounts payable".into(),
        ..BusinessDetailsInput::default()
    }
}

fn contact(name: &str) -> ContactInput {
    ContactInput {
        name: name.into(),
        customer: true,
        supplier: false,
        employee: false,
        customer_number: String::new(),
        supplier_number: String::new(),
        employee_number: String::new(),
        contact: String::new(),
        email: String::new(),
        phone: String::new(),
        address: Default::default(),
        delivery: Default::default(),
        vat_id: String::new(),
        tax_number: String::new(),
        registration: String::new(),
        endpoint_scheme: String::new(),
        endpoint_id: String::new(),
        buyer_reference: String::new(),
        iban: String::new(),
        bic: String::new(),
        currency: String::new(),
        terms: String::new(),
        tax_code: String::new(),
        exempt_reason: String::new(),
        exempt_certificate: String::new(),
        exempt_until: String::new(),
        income_account: String::new(),
        expense_account: String::new(),
        card_account: String::new(),
        prices_include_tax: false,
        discount: String::new(),
        credit_limit: String::new(),
        language: String::new(),
        document_format: DocumentFormat::Pdf,
        notes: String::new(),
        active: true,
    }
}

fn created(result: CommandResult) -> String {
    match result {
        CommandResult::ContactCreated(made)
        | CommandResult::TermsSaved(made)
        | CommandResult::TaxRateSaved(made)
        | CommandResult::TaxCodeSaved(made)
        | CommandResult::SeriesSaved(made) => made.id,
        other => panic!("expected something made, got {other:?}"),
    }
}

fn dispatch(app: &mut App, command: Command) -> Result<CommandResult, AppError> {
    Ok(app.dispatch(command)?.result)
}

fn undo(app: &mut App) {
    assert!(matches!(
        app.dispatch(Command::Undo).unwrap().result,
        CommandResult::Undone(_)
    ));
}

fn redo(app: &mut App) {
    assert!(matches!(
        app.dispatch(Command::Redo).unwrap().result,
        CommandResult::Redone(_)
    ));
}

fn healthy(app: &App) {
    let verify = app.verify_view().unwrap();
    assert!(verify.healthy, "{:?}", verify.problems);
}

#[test]
fn setting_up_makes_the_accounts_and_series_and_one_undo_takes_them_back() {
    let mut app = book();
    let before = app.content_digest().unwrap();
    assert!(!app.business_view().unwrap().set_up);
    dispatch(
        &mut app,
        Command::SetBusinessDetails(details("Harbor Lane Studio (made up)")),
    )
    .unwrap();
    let view = app.business_view().unwrap();
    assert!(view.set_up);
    assert_eq!(view.details.name, "Harbor Lane Studio (made up)");
    assert_eq!(view.receivable[0].path, "Assets:Accounts receivable");
    assert_eq!(view.payable[0].path, "Liabilities:Accounts payable");
    let series = app.series_view().unwrap().series;
    assert_eq!(series.len(), 9);
    let invoices = series
        .iter()
        .find(|one| one.series.kind == SeriesKind::Invoice)
        .unwrap();
    assert_eq!(invoices.next, "INV-2027-0001");
    let set_up = app.content_digest().unwrap();

    undo(&mut app);
    assert_eq!(app.content_digest().unwrap(), before);
    assert!(app.series_view().unwrap().series.is_empty());
    redo(&mut app);
    assert_eq!(app.content_digest().unwrap(), set_up);

    // Saving the same details again changes nothing.
    let unchanged = app
        .dispatch(Command::SetBusinessDetails(BusinessDetailsInput {
            receivable: String::new(),
            payable: String::new(),
            ..details("Harbor Lane Studio (made up)")
        }))
        .unwrap();
    assert!(unchanged.change_set.is_none());
    healthy(&app);
}

#[test]
fn a_receivable_account_must_be_an_asset_in_the_book_s_currency() {
    let mut app = book();
    let refused = dispatch(
        &mut app,
        Command::SetBusinessDetails(BusinessDetailsInput {
            receivable: "Liabilities:Credit card".into(),
            ..details("Studio (made up)")
        }),
    )
    .unwrap_err();
    assert_eq!(refused.code(), "business.account_kind");
    let refused = dispatch(
        &mut app,
        Command::SetBusinessDetails(BusinessDetailsInput {
            name: "  ".into(),
            ..details("x")
        }),
    )
    .unwrap_err();
    assert_eq!(refused.code(), "business.name_required");
}

#[test]
fn contacts_take_the_next_number_of_each_role_and_keep_it() {
    let mut app = book();
    dispatch(
        &mut app,
        Command::SetBusinessDetails(details("Studio (made up)")),
    )
    .unwrap();
    let bakery = created(
        dispatch(
            &mut app,
            Command::CreateContact(contact("Harbor Lane Bakery (made up)")),
        )
        .unwrap(),
    );
    let mill = created(
        dispatch(
            &mut app,
            Command::CreateContact(ContactInput {
                supplier: true,
                ..contact("Northmill Paper (made up)")
            }),
        )
        .unwrap(),
    );
    let view = app.contact_view(&mill).unwrap();
    assert_eq!(view.contact.customer_number, "C-0002");
    assert_eq!(view.contact.supplier_number, "S-0001");
    assert_eq!(
        app.contact_view(&bakery).unwrap().contact.customer_number,
        "C-0001"
    );

    // A number typed is kept; one taken is refused.
    let refused = dispatch(
        &mut app,
        Command::CreateContact(ContactInput {
            customer_number: "c-0001".into(),
            ..contact("Copycat (made up)")
        }),
    )
    .unwrap_err();
    assert_eq!(refused.code(), "contact.number_taken");

    // Changing a contact keeps its numbers, and the next is one more than the highest.
    dispatch(
        &mut app,
        Command::EditContact(EditContact {
            id: bakery.clone(),
            contact: ContactInput {
                email: "orders@example.com".into(),
                discount: "2.5".into(),
                credit_limit: "5000".into(),
                ..contact("Harbor Lane Bakery (made up)")
            },
        }),
    )
    .unwrap();
    let edited = app.contact_view(&bakery).unwrap();
    assert_eq!(edited.contact.customer_number, "C-0001");
    assert_eq!(edited.contact.discount, "2.5");
    assert_eq!(edited.contact.credit_limit, "5000.00");
    let list = app.contacts_view(&ContactsQuery::default()).unwrap();
    assert_eq!(list.next.customer, "C-0003");
    assert_eq!(list.customers, 2);
    assert_eq!(list.suppliers, 1);

    let suppliers = app
        .contacts_view(&ContactsQuery {
            role: Some(ContactRole::Supplier),
            ..ContactsQuery::default()
        })
        .unwrap();
    assert_eq!(suppliers.contacts.len(), 1);
    let found = app
        .contacts_view(&ContactsQuery {
            search: "BAKERY orders".into(),
            ..ContactsQuery::default()
        })
        .unwrap();
    assert_eq!(found.contacts.len(), 1);
    healthy(&app);
}

#[test]
fn a_contact_needs_a_name_and_a_role_and_goes_when_nothing_names_it() {
    let mut app = book();
    let refused = dispatch(
        &mut app,
        Command::CreateContact(ContactInput {
            customer: false,
            ..contact("Nobody (made up)")
        }),
    )
    .unwrap_err();
    assert_eq!(refused.code(), "contact.role_required");
    let refused = dispatch(&mut app, Command::CreateContact(contact(" "))).unwrap_err();
    assert_eq!(refused.code(), "contact.name_required");

    // With no series, a contact has no number until one is typed.
    let id =
        created(dispatch(&mut app, Command::CreateContact(contact("Loose (made up)"))).unwrap());
    assert_eq!(app.contact_view(&id).unwrap().contact.customer_number, "");
    assert!(app.contact_view(&id).unwrap().deletable);
    let before = app.content_digest().unwrap();
    dispatch(
        &mut app,
        Command::DeleteContact(ContactRef { id: id.clone() }),
    )
    .unwrap();
    assert!(app.contact_view(&id).is_err());
    undo(&mut app);
    assert_eq!(app.content_digest().unwrap(), before);
}

#[test]
fn an_iban_with_a_slip_in_it_is_refused() {
    let mut app = book();
    // Typed as it is printed, and in small letters.
    let id = created(
        dispatch(
            &mut app,
            Command::CreateContact(ContactInput {
                iban: " de36 0000 0000 0000 0000 00 ".into(),
                ..contact("Northmill Paper (made up)")
            }),
        )
        .unwrap(),
    );
    let iban = |app: &App| app.contact_view(&id).unwrap().contact.iban;
    assert_eq!(iban(&app), "DE36000000000000000000");

    // Two of its digits the wrong way round.
    let slip = "DE63 0000 0000 0000 0000 00";
    let change = |iban: &str| {
        Command::EditContact(EditContact {
            id: id.clone(),
            contact: ContactInput {
                iban: iban.into(),
                ..contact("Northmill Paper (made up)")
            },
        })
    };
    let refused = dispatch(&mut app, change(slip)).unwrap_err();
    assert_eq!(refused.code(), "iban.invalid");
    assert_eq!(refused.report().details["iban"], slip);
    let refused = dispatch(
        &mut app,
        Command::SetBusinessDetails(BusinessDetailsInput {
            iban: slip.into(),
            ..details("Studio (made up)")
        }),
    )
    .unwrap_err();
    assert_eq!(refused.code(), "iban.invalid");
    assert_eq!(iban(&app), "DE36000000000000000000");

    // None need be given.
    dispatch(&mut app, change(" ")).unwrap();
    assert_eq!(iban(&app), "");
}

#[test]
fn a_contact_in_another_currency_brings_the_currency_with_it() {
    let mut app = book();
    let id = created(
        dispatch(
            &mut app,
            Command::CreateContact(ContactInput {
                currency: "EUR".into(),
                credit_limit: "1000".into(),
                ..contact("Kontor am Hafen (made up)")
            }),
        )
        .unwrap(),
    );
    let view = app.contact_view(&id).unwrap();
    assert_eq!(
        view.currency.as_ref().map(|found| found.code.as_str()),
        Some("EUR")
    );
    assert_eq!(view.contact.currency, "EUR");
    // One undo takes back the contact and the currency it brought.
    undo(&mut app);
    assert!(app.contact_view(&id).is_err());
}

#[test]
fn terms_say_when_payment_is_due_and_cannot_go_while_named() {
    let mut app = book();
    let net30 = created(
        dispatch(
            &mut app,
            Command::SaveTerms(SaveTerms {
                id: None,
                terms: TermsInput {
                    name: "Net 30, 2% in 10".into(),
                    kind: TermsKindView::Days,
                    due: 30,
                    cutoff: 0,
                    discount_days: 10,
                    discount: "2".into(),
                    active: true,
                },
            }),
        )
        .unwrap(),
    );
    let terms = app.terms_view().unwrap().terms;
    let example = &terms[0];
    assert_eq!(example.example_date, "2027-01-15");
    assert_eq!(example.example_due, "2027-02-14");
    assert_eq!(example.example_discount.as_deref(), Some("2027-01-25"));

    let refused = dispatch(
        &mut app,
        Command::SaveTerms(SaveTerms {
            id: None,
            terms: TermsInput {
                name: "Odd".into(),
                kind: TermsKindView::NextMonth,
                due: 0,
                cutoff: 0,
                discount_days: 0,
                discount: String::new(),
                active: true,
            },
        }),
    )
    .unwrap_err();
    assert_eq!(refused.code(), "terms.invalid");

    dispatch(
        &mut app,
        Command::CreateContact(ContactInput {
            terms: net30.clone(),
            ..contact("Harbor Lane Bakery (made up)")
        }),
    )
    .unwrap();
    let refused = dispatch(
        &mut app,
        Command::DeleteTerms(grev_app::api::TermsRef { id: net30 }),
    )
    .unwrap_err();
    assert_eq!(refused.code(), "terms.in_use");
}

#[test]
fn a_code_adds_up_rates_that_change_on_dates() {
    let mut app = book();
    let state = created(
        dispatch(
            &mut app,
            Command::SaveTaxRate(SaveTaxRate {
                id: None,
                rate: TaxRateInput {
                    code: "ZZ".into(),
                    name: "A made-up state".into(),
                    sales_account: "Liabilities:Sales tax payable".into(),
                    purchases_account: String::new(),
                    active: true,
                    values: vec![
                        TaxRateValueInput {
                            id: None,
                            from: "2020-01-01".into(),
                            rate: "6".into(),
                            source: String::new(),
                        },
                        TaxRateValueInput {
                            id: None,
                            from: "2027-01-01".into(),
                            rate: "6.25".into(),
                            source: String::new(),
                        },
                    ],
                },
            }),
        )
        .unwrap(),
    );
    let city = created(
        dispatch(
            &mut app,
            Command::SaveTaxRate(SaveTaxRate {
                id: None,
                rate: TaxRateInput {
                    code: "ZZ-TOWN".into(),
                    name: "A made-up town".into(),
                    sales_account: "Liabilities:Sales tax payable".into(),
                    purchases_account: String::new(),
                    active: true,
                    values: vec![TaxRateValueInput {
                        id: None,
                        from: "2020-01-01".into(),
                        rate: "2.375".into(),
                        source: String::new(),
                    }],
                },
            }),
        )
        .unwrap(),
    );
    let code = created(
        dispatch(
            &mut app,
            Command::SaveTaxCode(SaveTaxCode {
                id: None,
                code: TaxCodeInput {
                    code: "TOWN".into(),
                    name: "Town".into(),
                    sales: true,
                    purchases: true,
                    recoverable: false,
                    self_assessed: false,
                    category: String::new(),
                    exemption_code: String::new(),
                    exemption_reason: String::new(),
                    discount_lowers: false,
                    notes: BTreeMap::new(),
                    active: true,
                    rates: vec!["ZZ".into(), city.clone()],
                },
            }),
        )
        .unwrap(),
    );
    let on = |day: &str| {
        app.tax_codes_view(&TaxCodesQuery {
            on: Some(day.into()),
        })
        .unwrap()
    };
    let in_2026 = on("2026-06-30");
    let town = in_2026.codes.iter().find(|found| found.id == code).unwrap();
    assert_eq!(town.rate.as_deref(), Some("8.375"));
    let in_2027 = on("2027-01-01");
    let town = in_2027.codes.iter().find(|found| found.id == code).unwrap();
    assert_eq!(town.rate.as_deref(), Some("8.625"));
    assert_eq!(town.rates.len(), 2);
    // Before any value, a code has no rate to give.
    let in_2019 = on("2019-12-31");
    assert_eq!(in_2019.codes[0].rate, None);
    // The made-up account was made once, and is shared.
    let rates = &in_2027.rates;
    assert!(rates.iter().all(|rate| {
        rate.sales_account
            .as_ref()
            .is_some_and(|account| account.path == "Liabilities:Sales tax payable")
    }));
    assert_eq!(
        rates.iter().find(|rate| rate.id == state).unwrap().used_by,
        vec!["TOWN".to_owned()]
    );

    // A rate a code adds up cannot go; nor can two values share a date.
    let refused = dispatch(
        &mut app,
        Command::DeleteTaxRate(TaxRef { id: state.clone() }),
    )
    .unwrap_err();
    assert_eq!(refused.code(), "tax.in_use");
    let refused = dispatch(
        &mut app,
        Command::SaveTaxRate(SaveTaxRate {
            id: Some(state),
            rate: TaxRateInput {
                code: "ZZ".into(),
                name: "A made-up state".into(),
                sales_account: String::new(),
                purchases_account: String::new(),
                active: true,
                values: vec![
                    TaxRateValueInput {
                        id: None,
                        from: "2020-01-01".into(),
                        rate: "6".into(),
                        source: String::new(),
                    },
                    TaxRateValueInput {
                        id: None,
                        from: "2020-01-01".into(),
                        rate: "7".into(),
                        source: String::new(),
                    },
                ],
            },
        }),
    )
    .unwrap_err();
    assert_eq!(refused.code(), "tax.value_date_taken");
    let refused = dispatch(
        &mut app,
        Command::SaveTaxCode(SaveTaxCode {
            id: None,
            code: TaxCodeInput {
                code: "town".into(),
                name: String::new(),
                sales: true,
                purchases: true,
                recoverable: false,
                self_assessed: false,
                category: String::new(),
                exemption_code: String::new(),
                exemption_reason: String::new(),
                discount_lowers: false,
                notes: BTreeMap::new(),
                active: true,
                rates: Vec::new(),
            },
        }),
    )
    .unwrap_err();
    assert_eq!(refused.code(), "tax.code_taken");
    healthy(&app);
}

#[test]
fn installing_packs_gives_their_codes_and_rates_once() {
    let mut app = book();
    let packs = app.tax_packs_view().unwrap().packs;
    let us = packs.iter().find(|pack| pack.id == "us").unwrap();
    assert!(
        us.choices
            .iter()
            .any(|choice| choice.code == "WA" && !choice.installed)
    );
    assert!(us.choices.iter().any(|choice| choice.none));

    let before = app.content_digest().unwrap();
    let installed = dispatch(
        &mut app,
        Command::InstallTaxPack(InstallTaxPack {
            pack: "us".into(),
            choices: vec!["WA".into()],
            sales_account: "Liabilities:Sales tax payable".into(),
            purchases_account: String::new(),
            account_per_rate: true,
        }),
    )
    .unwrap();
    match installed {
        // The state's code, and the codes for exempt and untaxed sales.
        CommandResult::TaxPackInstalled(counts) => {
            assert_eq!((counts.codes, counts.rates), (3, 1));
        }
        other => panic!("expected a pack installed, got {other:?}"),
    }
    let view = app.tax_codes_view(&TaxCodesQuery::default()).unwrap();
    let wa = view
        .rates
        .iter()
        .find(|rate| rate.rate.code == "WA")
        .unwrap();
    assert_eq!(wa.pack, "us");
    assert_eq!(
        wa.sales_account
            .as_ref()
            .map(|account| account.path.as_str()),
        Some("Liabilities:Sales tax payable:WA")
    );
    assert!(!wa.rate.values[0].source.is_empty());
    // Installing again adds nothing.
    let again = app
        .dispatch(Command::InstallTaxPack(InstallTaxPack {
            pack: "us".into(),
            choices: vec!["WA".into()],
            sales_account: "Liabilities:Sales tax payable".into(),
            purchases_account: String::new(),
            account_per_rate: true,
        }))
        .unwrap();
    assert!(again.change_set.is_none());

    // The German pack needs somewhere for input tax, and dates its rates.
    let refused = dispatch(
        &mut app,
        Command::InstallTaxPack(InstallTaxPack {
            pack: "de".into(),
            choices: Vec::new(),
            sales_account: "Liabilities:VAT payable".into(),
            purchases_account: String::new(),
            account_per_rate: false,
        }),
    )
    .unwrap_err();
    assert_eq!(refused.code(), "tax.pack_purchases_account");
    dispatch(
        &mut app,
        Command::InstallTaxPack(InstallTaxPack {
            pack: "de".into(),
            choices: Vec::new(),
            sales_account: "Liabilities:VAT payable".into(),
            purchases_account: "Assets:Input VAT".into(),
            account_per_rate: false,
        }),
    )
    .unwrap();
    let rate_on = |app: &App, day: &str, code: &str| {
        app.tax_codes_view(&TaxCodesQuery {
            on: Some(day.into()),
        })
        .unwrap()
        .codes
        .into_iter()
        .find(|found| found.code.code == code)
        .and_then(|found| found.rate)
    };
    assert_eq!(rate_on(&app, "2020-08-15", "DE19").as_deref(), Some("16"));
    assert_eq!(rate_on(&app, "2021-01-01", "DE19").as_deref(), Some("19"));
    assert_eq!(rate_on(&app, "2020-12-31", "DE7").as_deref(), Some("5"));
    assert_eq!(rate_on(&app, "2026-06-30", "DE-KU").as_deref(), Some("0"));
    let unknown = dispatch(
        &mut app,
        Command::InstallTaxPack(InstallTaxPack {
            pack: "us".into(),
            choices: vec!["XX".into()],
            sales_account: "Liabilities:Sales tax payable".into(),
            purchases_account: String::new(),
            account_per_rate: false,
        }),
    )
    .unwrap_err();
    assert_eq!(unknown.code(), "tax.pack_choice");

    undo(&mut app);
    undo(&mut app);
    assert_eq!(app.content_digest().unwrap(), before);
    healthy(&app);
}

#[test]
fn local_rates_come_in_from_a_file_and_again_only_where_they_changed() {
    let mut app = book();
    let file = "Location,Location Code,Rate,Effective Date\n\
                Alpha (made up),A1,2.25,2027-04-01\n\
                Beta (made up),B2,3.1,2027-04-01\n";
    let input = |content: &str| TaxRateFileInput {
        file_name: "local-rates.csv".into(),
        content: STANDARD.encode(content),
        layout: None,
        from: None,
        usual_date_order: None,
        only: Vec::new(),
        sales_account: "Liabilities:Sales tax payable".into(),
    };
    let preview = app.preview_tax_rates(&input(file)).unwrap();
    assert!(preview.complete, "{:?}", preview.layout);
    assert_eq!(preview.count, 2);
    assert!(
        preview
            .lines
            .iter()
            .all(|line| line.change == TaxRateChange::New)
    );
    dispatch(&mut app, Command::ImportTaxRates(input(file))).unwrap();
    let view = app
        .tax_codes_view(&TaxCodesQuery {
            on: Some("2027-04-01".into()),
        })
        .unwrap();
    let alpha = view
        .rates
        .iter()
        .find(|rate| rate.rate.code == "A1")
        .unwrap();
    assert_eq!(alpha.today.as_deref(), Some("2.25"));
    assert_eq!(alpha.rate.name, "Alpha (made up)");
    assert_eq!(alpha.rate.values[0].source, "local-rates.csv");

    // The same file again changes nothing; a new value for one is a new value.
    let again = app.dispatch(Command::ImportTaxRates(input(file))).unwrap();
    assert!(again.change_set.is_none());
    let later = "Location,Location Code,Rate,Effective Date\n\
                 Alpha (made up),A1,2.25,2027-04-01\n\
                 Beta (made up),B2,3.3,2027-10-01\n";
    let preview = app.preview_tax_rates(&input(later)).unwrap();
    let changes: Vec<TaxRateChange> = preview.lines.iter().map(|line| line.change).collect();
    assert_eq!(changes, [TaxRateChange::Same, TaxRateChange::Value]);
    dispatch(&mut app, Command::ImportTaxRates(input(later))).unwrap();
    let view = app
        .tax_codes_view(&TaxCodesQuery {
            on: Some("2027-10-01".into()),
        })
        .unwrap();
    let beta = view
        .rates
        .iter()
        .find(|rate| rate.rate.code == "B2")
        .unwrap();
    assert_eq!(beta.today.as_deref(), Some("3.3"));
    assert_eq!(beta.rate.values.len(), 2);

    // A file that never says when its rates take effect needs a date given.
    let undated = "code,rate\nC3,1.5\n";
    let preview = app.preview_tax_rates(&input(undated)).unwrap();
    assert!(!preview.complete);
    let refused = dispatch(&mut app, Command::ImportTaxRates(input(undated))).unwrap_err();
    assert_eq!(refused.code(), "tax.rates_unreadable");
    let dated = TaxRateFileInput {
        from: Some("2027-01-01".into()),
        ..input(undated)
    };
    dispatch(&mut app, Command::ImportTaxRates(dated)).unwrap();
    healthy(&app);
}

#[test]
fn a_series_writes_its_numbers_and_one_of_a_kind_is_active() {
    let mut app = book();
    dispatch(
        &mut app,
        Command::SetBusinessDetails(details("Studio (made up)")),
    )
    .unwrap();
    let refused = dispatch(
        &mut app,
        Command::SaveSeries(SaveSeries {
            id: None,
            series: SeriesInput {
                kind: SeriesKind::Invoice,
                name: "Yearly without a year".into(),
                pattern: "INV-{number:4}".into(),
                yearly: true,
                first: 1,
                active: true,
            },
        }),
    )
    .unwrap_err();
    assert_eq!(refused.code(), "series.year_missing");
    let refused = dispatch(
        &mut app,
        Command::SaveSeries(SaveSeries {
            id: None,
            series: SeriesInput {
                kind: SeriesKind::Invoice,
                name: "No number".into(),
                pattern: "INV-{year}".into(),
                yearly: true,
                first: 1,
                active: true,
            },
        }),
    )
    .unwrap_err();
    assert_eq!(refused.code(), "series.pattern_invalid");

    let carried = created(
        dispatch(
            &mut app,
            Command::SaveSeries(SaveSeries {
                id: None,
                series: SeriesInput {
                    kind: SeriesKind::Invoice,
                    name: "Carried on".into(),
                    pattern: "{number:6}".into(),
                    yearly: false,
                    first: 42,
                    active: true,
                },
            }),
        )
        .unwrap(),
    );
    let series = app.series_view().unwrap().series;
    let invoices: Vec<_> = series
        .iter()
        .filter(|one| one.series.kind == SeriesKind::Invoice)
        .collect();
    assert_eq!(invoices.len(), 2);
    assert_eq!(invoices[0].id, carried, "the active one comes first");
    assert_eq!(invoices[0].next, "000042");
    assert!(!invoices[1].series.active);
    healthy(&app);
}
