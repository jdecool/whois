# Quality checks

The test suite makes requests to the application through Laravel's in-memory HTTP client, and answers the application's requests to the IANA directory and the registries with canned responses from the framework's HTTP client fake.
Unit tests of the RDAP client fake only the IANA directory and let its requests reach a local HTTPS registry, so they cover its transport settings: HTTPS only, and redirects followed only within the same origin, up to 3 redirects (4 requests).
Functional tests live in `tests/functional` and use `#[laravel::test]`, which runs each test inside its own application, built by `src/testing.rs`, with its own clock, cache and HTTP client fake.
Tests read the committed `.env.testing` instead of `.env`, so a local `.env` never changes them.
Each functional test runs on an in-memory SQLite database that the framework's `refresh_database` migrates for it, in a transaction rolled back when the test ends.
Numbered copies on disk are avoided because the framework can hand a copy to the next test before the previous test's connection has released it.
Unit tests cover domain validation, the API's repeated parameter check, RDAP normalization and the fields compared between registration snapshots.
Functional tests cover the JSON and HTML contracts, input validation, redirects, embedded assets, registry fallback, the shared directory cache, the lookup form with its CSRF and privacy handling, the recent lookups and the registration history.
They move the application's clock with the framework's time travel instead of waiting.
The test suite can run with network access limited to loopback after Cargo dependencies have been downloaded.

Install the tools with Rust 1.99.1 active, the version used by CI.

```sh
rustup component add rustfmt clippy llvm-tools-preview
cargo install --locked cargo-audit cargo-mutants
cargo install --locked --version 0.9.3 cargo-llvm-cov
```

| Command | Result |
| --- | --- |
| `make qa` | Check formatting, run Clippy and tests with the lockfile, and audit dependencies for known vulnerabilities. |
| `make audit` | Check `Cargo.lock` against the RustSec advisory database. |
| `make coverage` | Print line, region and function coverage and write an HTML report at `target/coverage/html/index.html`. |
| `make mutations` | Run the full mutation suite and write the report to `target/mutations/mutants.out/`. Make reports a failure if mutants survive or tests time out. |

The [QA workflow](../.github/workflows/qa.yml) runs on pushes and pull requests.
The format, lint, test and audit job fails on errors.
The workflow uploads the HTML coverage report without a minimum coverage threshold.
During mutation calibration, surviving mutants and timed-out mutation scenarios appear in the report without failing the job.
A failed baseline or tool error still fails the mutation job.

Run the same workflow locally from a Git working tree using Docker and `act`.

```sh
act pull_request --artifact-server-path "$PWD/target/act-artifacts"
act pull_request -j checks
```

The runner image supports ARM64 and AMD64.
On Apple Silicon, use `--container-architecture linux/arm64` to select the native image.
The full run stores uploaded artifacts under `target/act-artifacts/`.
