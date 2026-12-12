define WHOIS_BANNER
#     #  #
#     #  #
#     #  #           #
#  #  #  ###    ##       ###
#  #  #  #  #  #  #  #   #
 # # #   #  #  #  #  #    ##
  # #    #  #   ##   #  ###
endef

$(info $(WHOIS_BANNER))
$(info )

APP := whois-rdap
MACOS_TARGET := aarch64-apple-darwin
LINUX_TARGET := x86_64-unknown-linux-gnu
CROSS_IMAGE := whois-rdap-cross:rust-1.99.1
DOCKER_PLATFORM ?= linux/arm64

.DEFAULT_GOAL := help

.PHONY: run compile compile-all compile-macos compile-linux help
run: ## Build for this machine, migrate whois.sqlite and start the server on http://127.0.0.1:8000
	@# `key:generate` creates `.env` from `.env.example`, and refuses to replace a key.
	@grep -qs '^APP_KEY=.' .env || cargo run --locked --release -- key:generate
	cargo run --locked --release -- migrate --force
	cargo run --locked --release

compile: compile-all

compile-all: compile-macos compile-linux ## Build both binaries

compile-macos: ## Build for macOS ARM64
	cargo build --locked --release --target $(MACOS_TARGET)
	mkdir -p dist
	@set -e; tmp=$$(mktemp dist/.macos.XXXXXX); trap 'rm -f "$$tmp"' EXIT; \
		install -m 755 target/$(MACOS_TARGET)/release/$(APP) "$$tmp"; \
		mv -f "$$tmp" dist/$(APP)-macos-arm64

compile-linux: ## Build for Linux x86_64 using Docker
	docker build --platform $(DOCKER_PLATFORM) -f Dockerfile.cross -t $(CROSS_IMAGE) .
	docker run --rm --platform $(DOCKER_PLATFORM) \
		-v "$(CURDIR):/work" -w /work \
		-v whois-rdap-cargo:/usr/local/cargo/registry \
		-v whois-rdap-linux-target:/build \
		-e CARGO_TARGET_DIR=/build $(CROSS_IMAGE) \
		sh -ec 'cargo build --locked --release --target $(LINUX_TARGET); mkdir -p dist; cp /build/$(LINUX_TARGET)/release/$(APP) dist/$(APP)-linux-x86_64'

help: ## Show this help
	@awk 'BEGIN { print "Usage: make <target>\n" } /^[[:alnum:]_-]+:.*## / { split($$0, target, ":"); sub(/^.*## /, ""); printf "  %-15s %s\n", target[1], $$0 }' Makefile

COVERAGE_EXCLUDE := (^|/)(functional_tests(/|\.rs$$)|tests\.rs$$)

.PHONY: qa fmt-check lint test audit coverage mutations
qa: fmt-check lint test audit ## Run the blocking QA checks

fmt-check: ## Check Rust formatting
	cargo fmt --all -- --check

lint: ## Run Clippy with warnings treated as errors
	cargo clippy --locked --all-targets --all-features -- -D warnings

test: ## Run unit and functional tests
	cargo test --locked --all-features

audit: ## Check Cargo.lock against the RustSec advisory database
	cargo audit --file Cargo.lock

coverage: ## Write the HTML coverage report and print a summary
	cargo llvm-cov --locked --all-features --ignore-filename-regex '$(COVERAGE_EXCLUDE)' --html --output-dir target/coverage
	cargo llvm-cov report --ignore-filename-regex '$(COVERAGE_EXCLUDE)'

mutations: ## Run mutation testing and write the full report
	mkdir -p target/mutations
	cargo mutants --cargo-arg=--locked --jobs 2 --output target/mutations
