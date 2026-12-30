# Helping with Grev

Reports of faults, ideas and changes to the code are all welcome.

## Reporting a fault

Use [the form](https://github.com/escher-lab/Grev/issues/new/choose). **Never attach a real book, bank
statement, receipt or key.** Anyone can read what is posted on GitHub, and it is hard to take back.
Show the fault in a made-up book instead. A security problem goes [another way](SECURITY.md).

## Changing the code

[Working on it](README.md#working-on-it) says what to install and how to run Grev. Before a large
change, open an issue about it first, so that no work is wasted.

Six checks must pass. GitHub runs them again on every change:

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm exec biome check .
pnpm --filter @grev/ui check
pnpm --filter @grev/ui test
```

What the code keeps to:

- **Made-up data only.** Tests, samples and pictures never hold anybody's real accounts or papers.
- **Nothing copied from GnuCash.** It is read as a specification of formats and behaviour. None of
  its code, templates, translations or sample books belongs here.
- **Every write to a book is one recorded change set,** which undo and redo cover.
- **A migration that has been released is never edited.** A change to the schema is a new migration.
- **Errors are codes.** Every word on screen is in `apps/desktop/ui/src/i18n/en.ts`.
- **The interface's types are generated from the Rust ones.** After changing
  `crates/grev-app/src/api.rs`, write them again with
  `cargo run -p grev-cli -- bindings --out apps/desktop/ui/src/engine/bindings.ts`.
- **A new dependency needs a reason,** and a licence that fits together with the GNU General Public
  License, version 3. Say in the change what its licence is.

## Making a release

This is for those who look after Grev.

1. Raise the version in `Cargo.toml`, and say in `CHANGELOG.md` what has changed. People read that in
   the app before they install, so it is written for them.
2. Run `node tools/release/actions.mjs`. It says which of the actions that GitHub's checks use have a
   newer version. Each is named by its exact commit, so none of them changes by itself.
3. Once every check of `main` has passed on GitHub, tag that commit with the version, such as
   `v0.1.0`, and push the tag. Everything is built and tried again, and then waits for a yes on the
   page of that run.
4. After the yes, the installer is signed, and a draft of the release is made. Read it, and press
   Publish. Installed copies that may look for new versions find it within a day.

A tag such as `v0.1.0-try.1` tries all of it. Its draft says that it is only a trial, and both are to
be deleted, never published.

Installed copies trust the key that they were built to trust, and no other. If that key or its
password is lost, everybody has to install the next version by hand.

## The licence of what you send

By sending a change you agree that it is under the same licence as Grev: the GNU General Public
License, version 3 or any later version, with the [permission added to it](GPL-EXCEPTION.md).
The copyright in your change stays yours.
