# Everyday tasks. Run `just` to list them. (Needs https://just.systems; every recipe is
# an ordinary command you can also run by hand.)

set windows-shell := ["powershell.exe", "-NoLogo", "-Command"]

default:
    @just --list

# Install the interface's dependencies.
setup:
    pnpm install

# Run every test: the engine's, then the interface's.
test:
    cargo test --workspace
    pnpm --filter @grev/ui test

# Look at every page and drawer in a hidden Edge, and work the app by keyboard alone.
screens:
    cargo build -p grev-cli
    pnpm --filter @grev/ui screens

# Check formatting, lints and types without changing anything.
check:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    pnpm --filter @grev/ui check
    pnpm exec biome check .

# Format everything.
format:
    cargo fmt --all
    pnpm exec biome check --write .

# Regenerate the TypeScript the interface is built against, from the Rust types.
bindings:
    cargo run -p grev-cli -- bindings --out apps/desktop/ui/src/engine/bindings.ts

# Run the desktop app, reloading as the code changes.
dev:
    pnpm --filter @grev/desktop tauri dev

# Serve one book over a local port, for the interface in an ordinary browser.
serve book:
    cargo run -p grev-cli -- serve "{{book}}"

# Run the interface alone at http://localhost:5173. Needs `just serve` running.
ui:
    pnpm --filter @grev/ui dev

# Build an installer for Windows, with PDFium and the models inside it. It has a build folder of
# its own, target/desktop: Windows does not tell the desktop app's Grev.exe from the command
# line's grev.exe.
installer:
    node tools/native/fetch.mjs
    pnpm --filter @grev/desktop installer
