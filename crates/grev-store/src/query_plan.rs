//! How SQLite means to answer a statement, for tests that hold a query to the indexes it should
//! use: with no statistics kept, SQLite can choose a way that reads far more than it needs.

/// The steps of `sql`'s plan, one to a line.
pub(crate) fn plan(store: &crate::Store, sql: &str, arguments: &[&str]) -> String {
    let read = store.read();
    let mut statement = read
        .conn
        .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
        .unwrap();
    let steps = statement
        .query_map(rusqlite::params_from_iter(arguments), |row| {
            row.get::<_, String>(3)
        })
        .unwrap();
    steps.map(Result::unwrap).collect::<Vec<_>>().join("\n")
}
