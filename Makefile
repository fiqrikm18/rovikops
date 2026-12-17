# omnissh build automation.
#
# Every target wraps a plain cargo command, so the same steps work in an
# IDE task, in CI, and from a terminal. On Windows install make with
# scoop or choco; without make, run the cargo commands directly.

CARGO ?= cargo
CLI := omnissh-cli

.PHONY: help setup build run check lint fmt fmt-check test doc ci clean

help:
	@echo "omnissh targets:"
	@echo "  setup      install the toolchain pinned in rust-toolchain.toml"
	@echo "  build      build every crate"
	@echo "  run        run the omnissh CLI"
	@echo "  check      type-check every crate, tests included"
	@echo "  lint       clippy with warnings denied"
	@echo "  fmt        format all code"
	@echo "  fmt-check  fail if any code is unformatted"
	@echo "  test       run the test suite"
	@echo "  doc        build local documentation"
	@echo "  ci         run the same gates as GitHub Actions"
	@echo "  clean      remove build artifacts"

setup:
	rustup show

build:
	$(CARGO) build --workspace

run:
	$(CARGO) run -p $(CLI)

check:
	$(CARGO) check --workspace --all-targets

lint:
	$(CARGO) clippy --workspace --all-targets -- -D warnings

fmt:
	$(CARGO) fmt --all

fmt-check:
	$(CARGO) fmt --all -- --check

test:
	$(CARGO) test --workspace

doc:
	$(CARGO) doc --workspace --no-deps

ci:
	$(CARGO) fmt --all -- --check
	$(CARGO) clippy --workspace --all-targets -- -D warnings
	$(CARGO) test --workspace
	$(CARGO) build --workspace

clean:
	$(CARGO) clean
