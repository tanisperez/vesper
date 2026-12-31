.DEFAULT_GOAL := help

.PHONY: help run desktop build release install uninstall install-session uninstall-session check lint lint-fix format format-check test clean

help:
	@echo "Usage: make [target]"
	@echo ""
	@echo "  run           Build and run the bar (debug) on the current desktop"
	@echo "  desktop       Build and run the whole desktop (debug) in a window"
	@echo "  build         Build in debug mode"
	@echo "  release       Build an optimized release binary"
	@echo "  install       Build and install for this user under ~/.local (PREFIX=...)"
	@echo "  uninstall     Remove what make install put under PREFIX"
	@echo "  install-session    Install the desktop for the whole computer (SYSTEM_PREFIX=...), with sudo"
	@echo "  uninstall-session  Remove it"
	@echo "  check         Fast type-check without producing a binary"
	@echo "  lint          Run Clippy (warnings are errors)"
	@echo "  lint-fix      Run Clippy and apply automatic fixes"
	@echo "  format        Format all Rust code with rustfmt"
	@echo "  format-check  Check formatting without modifying files"
	@echo "  test          Run all tests"
	@echo "  clean         Remove build artifacts"

run:
	cargo run --bin vesper-shell -- $(ARGS)

desktop:
	cargo build
	PATH="$(CURDIR)/target/debug:$$PATH" cargo run --bin vesper -- $(ARGS)

build:
	cargo build

release:
	cargo build --release

PREFIX ?= $(HOME)/.local

install: release
	packaging/linux/install.sh target/release/vesper-shell $(PREFIX)

uninstall:
	packaging/linux/install.sh --uninstall $(PREFIX)

SYSTEM_PREFIX ?= /usr/local

install-session: release
	sudo packaging/session/install.sh target/release $(SYSTEM_PREFIX)

uninstall-session:
	sudo packaging/session/install.sh --uninstall $(SYSTEM_PREFIX)

check:
	cargo check --all-targets

lint:
	cargo clippy --all-targets -- -D warnings

lint-fix:
	cargo clippy --all-targets --fix --allow-dirty --allow-staged

format:
	cargo fmt --all

format-check:
	cargo fmt --all -- --check

test:
	cargo test --all-targets

clean:
	cargo clean
