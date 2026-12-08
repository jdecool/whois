# Quality checks

The test suite uses Laravel's in-memory HTTP client and a local HTTPS server for canned IANA directory and registry responses.
Unit tests cover domain and query validation and RDAP normalization.
Functional tests cover the JSON and HTML contracts, redirects, embedded assets, registry fallback and the shared directory cache.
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
