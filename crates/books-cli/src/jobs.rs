//! Jobs, the costs waiting to be charged on to customers, and answers to quotes, at a terminal.

use std::fmt::Write as _;
use std::path::Path;

use books_app::api::{
    Command, CommandResult, CostView, CostsQuery, CostsView, InvoiceRef, JobPage, JobRef,
    JobSummary, JobsQuery, JobsView, SaveJob,
};

use crate::invoices::{kind_words, state_words};
use crate::{Failure, open, print, render_outcome, widest};

fn usage(what: impl Into<String>) -> Failure {
    Failure::Usage(what.into())
}

/// What `books job` was given; anything left out keeps what the job has.
#[derive(Default)]
pub(crate) struct JobArguments<'a> {
    pub add: Option<&'a str>,
    pub edit: Option<&'a str>,
    pub close: Option<&'a str>,
    pub reopen: Option<&'a str>,
    pub show: Option<&'a str>,
    pub delete: Option<&'a str>,
    pub contact: Option<&'a str>,
    pub name: Option<&'a str>,
    pub number: Option<&'a str>,
    pub reference: Option<&'a str>,
    pub rate: Option<&'a str>,
    pub notes: Option<&'a str>,
}

/// Adds, changes, closes, reopens, shows or deletes a job.
pub(crate) fn job(dir: &Path, json: bool, given: &JobArguments<'_>) -> Result<(), Failure> {
    let mut app = open(dir)?;
    if let Some(reference) = given.show {
        let page = app.job_view(&JobRef {
            id: reference.to_owned(),
        })?;
        print(json, &page, || render_job(&page));
        return Ok(());
    }
    if let Some(reference) = given.delete {
        let outcome = app.dispatch(Command::DeleteJob(JobRef {
            id: reference.to_owned(),
        }))?;
        print(json, &outcome, || render_outcome(&outcome));
        return Ok(());
    }
    let request = if let Some(name) = given.add {
        let contact = given
            .contact
            .ok_or_else(|| usage("a new job needs the contact it is for: --for"))?;
        SaveJob {
            id: None,
            contact: contact.to_owned(),
            number: given.number.unwrap_or_default().to_owned(),
            name: name.to_owned(),
            reference: given.reference.unwrap_or_default().to_owned(),
            rate: given.rate.unwrap_or_default().to_owned(),
            notes: given.notes.unwrap_or_default().to_owned(),
            open: true,
        }
    } else {
        let (reference, open) = match (given.edit, given.close, given.reopen) {
            (Some(reference), None, None) => (reference, None),
            (None, Some(reference), None) => (reference, Some(false)),
            (None, None, Some(reference)) => (reference, Some(true)),
            (None, None, None) => {
                return Err(usage(
                    "say what to do: --add, --edit, --close, --reopen, --show or --delete",
                ));
            }
            _ => return Err(usage("give only one of --edit, --close and --reopen")),
        };
        let page = app.job_view(&JobRef {
            id: reference.to_owned(),
        })?;
        let kept = |given: Option<&str>, kept: &str| given.unwrap_or(kept).to_owned();
        SaveJob {
            id: Some(page.id.clone()),
            contact: String::new(),
            number: kept(given.number, &page.number),
            name: kept(given.name, &page.name),
            reference: kept(given.reference, &page.reference),
            rate: kept(given.rate, &page.rate),
            notes: kept(given.notes, &page.notes),
            open: open.unwrap_or(page.open),
        }
    };
    let outcome = app.dispatch(Command::SaveJob(request))?;
    print(json, &outcome, || render_outcome(&outcome));
    Ok(())
}

fn render_job(page: &JobPage) -> String {
    let code = &page.currency.code;
    let mut out = format!(
        "Job {} {}, for {}{}\n",
        page.number,
        page.name,
        page.contact.name,
        if page.open { "" } else { " (closed)" }
    );
    if !page.reference.is_empty() {
        let _ = writeln!(out, "Their reference {}", page.reference);
    }
    if !page.rate.is_empty() {
        let _ = writeln!(out, "Charged at {} a unit", page.rate);
    }
    let figures = &page.figures;
    let _ = writeln!(
        out,
        "Income {}  Costs {}  Income less costs {} {code}",
        figures.income, figures.costs, figures.margin
    );
    if figures.other_currencies > 0 {
        let _ = writeln!(
            out,
            "{} document(s) in other currencies are not counted.",
            figures.other_currencies
        );
    }
    if !page.notes.is_empty() {
        let _ = writeln!(out, "{}", page.notes);
    }
    out.push('\n');
    if page.documents.is_empty() {
        out.push_str("No documents name it yet.\n");
    } else {
        let number = widest(page.documents.iter().map(|doc| doc.number.as_str())).max(7);
        let total = widest(page.documents.iter().map(|doc| doc.total.as_str())).max(5);
        for document in &page.documents {
            let number_text = if document.number.is_empty() {
                "(draft)"
            } else {
                document.number.as_str()
            };
            let _ = writeln!(
                out,
                "{number_text:<number$}  {}  {:<18}  {:>total$} {}  {}",
                document.date,
                kind_words(document.kind),
                document.total,
                document.currency.code,
                state_words(document.kind, document.state)
            );
        }
    }
    if !page.costs_waiting.is_empty() {
        out.push_str("\nCosts waiting to be charged on:\n");
        out.push_str(&render_cost_rows(&page.costs_waiting));
    }
    out
}

/// Lists the jobs.
pub(crate) fn jobs(
    dir: &Path,
    json: bool,
    contact: Option<&str>,
    closed: bool,
    search: Option<&str>,
) -> Result<(), Failure> {
    let app = open(dir)?;
    let query = JobsQuery {
        contact: contact.map(str::to_owned),
        closed,
        search: search.unwrap_or_default().to_owned(),
    };
    let view = app.jobs_view(&query)?;
    print(json, &view, || render_jobs(&view, &query));
    Ok(())
}

fn render_jobs(view: &JobsView, query: &JobsQuery) -> String {
    if view.jobs.is_empty() {
        // Jobs the list leaves out are not jobs the book is without.
        return if !query.closed && view.tiles.closed > 0 {
            "No open job matches. Add --closed to look among closed ones too.\n"
        } else if query.contact.is_some() || view.tiles.open + view.tiles.closed > 0 {
            "No job matches.\n"
        } else {
            "No jobs yet.\n"
        }
        .to_owned();
    }
    let code = &view.currency.code;
    let number = widest(view.jobs.iter().map(|job| job.number.as_str())).max(6);
    let name = widest(view.jobs.iter().map(|job| job.name.as_str())).max(4);
    let contact = widest(view.jobs.iter().map(|job| job.contact_name.as_str())).max(3);
    let income = widest(view.jobs.iter().map(|job| job.figures.income.as_str())).max(6);
    let costs = widest(view.jobs.iter().map(|job| job.figures.costs.as_str())).max(5);
    let margin = widest(view.jobs.iter().map(|job| job.figures.margin.as_str())).max(17);
    let mut out = format!("Figures in {code}.\n\n");
    let _ = writeln!(
        out,
        "{:<number$}  {:<name$}  {:<contact$}  {:>income$}  {:>costs$}  {:>margin$}  Waiting  State",
        "Number", "Name", "For", "Income", "Costs", "Income less costs"
    );
    for job in &view.jobs {
        let _ = writeln!(
            out,
            "{:<number$}  {:<name$}  {:<contact$}  {:>income$}  {:>costs$}  {:>margin$}  {:>7}  {}",
            job.number,
            job.name,
            job.contact_name,
            job.figures.income,
            job.figures.costs,
            job.figures.margin,
            job.costs_waiting,
            if job.open { "Open" } else { "Closed" }
        );
    }
    // What the figures leave out, under the table.
    let left_out: Vec<&JobSummary> = view
        .jobs
        .iter()
        .filter(|job| job.figures.other_currencies > 0)
        .collect();
    if !left_out.is_empty() {
        out.push('\n');
    }
    for job in left_out {
        let name = if job.number.is_empty() {
            &job.name
        } else {
            &job.number
        };
        let _ = writeln!(
            out,
            "{name}: {} document(s) in other currencies are not counted.",
            job.figures.other_currencies
        );
    }
    out
}

/// Lists the costs waiting to be charged on.
pub(crate) fn costs(
    dir: &Path,
    json: bool,
    contact: Option<&str>,
    job: Option<&str>,
) -> Result<(), Failure> {
    let app = open(dir)?;
    let view = app.costs_view(&CostsQuery {
        contact: contact.map(str::to_owned),
        job: job.map(str::to_owned),
        currency: None,
    })?;
    print(json, &view, || render_costs(&view));
    Ok(())
}

fn render_costs(view: &CostsView) -> String {
    if view.costs.is_empty() {
        return "No costs wait to be charged on.\n".to_owned();
    }
    let mut out = String::from("Costs waiting to be charged on, oldest first:\n");
    out.push_str(&render_cost_rows(&view.costs));
    out.push_str(
        "\nAdd them to a new invoice with `books invoice --new --to <customer> --charge-costs`.\n",
    );
    out
}

fn render_cost_rows(costs: &[CostView]) -> String {
    let mut out = String::new();
    let bill = widest(costs.iter().map(|cost| cost.bill.number.as_str())).max(4);
    let description = widest(costs.iter().map(|cost| cost.description.as_str())).max(4);
    let net = widest(costs.iter().map(|cost| cost.net.as_str())).max(3);
    for cost in costs {
        let job = cost
            .job
            .as_ref()
            .map(|job| format!("  job {}", job.number))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "  {:<bill$}  {}  {:<description$}  {:>net$} {}  for {}{job}",
            cost.bill.number,
            cost.bill.date,
            cost.description,
            cost.net,
            cost.currency.code,
            cost.contact.name
        );
    }
    out
}

/// What is done with a quote.
#[derive(Clone, Copy)]
pub(crate) enum QuoteAnswer {
    Accept,
    Decline,
    Invoice,
}

/// Records a customer's answer to a quote, or makes an invoice of an accepted one.
pub(crate) fn answer_quote(
    dir: &Path,
    json: bool,
    reference: &str,
    answer: QuoteAnswer,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    let request = InvoiceRef {
        id: reference.to_owned(),
    };
    let outcome = app.dispatch(match answer {
        QuoteAnswer::Accept => Command::AcceptQuote(request),
        QuoteAnswer::Decline => Command::DeclineQuote(request),
        QuoteAnswer::Invoice => Command::QuoteToInvoice(request),
    })?;
    print(json, &outcome, || match &outcome.result {
        CommandResult::QuoteConverted(made) => format!(
            "{}Its id is {}; issue it with `books invoice --issue {}`.\n",
            render_outcome(&outcome),
            made.id,
            made.id
        ),
        _ => render_outcome(&outcome),
    });
    Ok(())
}
