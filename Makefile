SCRIPTS := $(wildcard crates/cli/scripts/*.dj)
SCRIPT ?= $(SCRIPTS)
SEED ?= $(shell date +%s)
STEPS ?= 2000

.PHONY: help run check test dj repl map bless fuzz

help:
	@echo "make run [MUSIC=folder]   open the app"
	@echo "make check                formatting, lints and every test"
	@echo "make test                 every test"
	@echo "make dj [SCRIPT=file]     run scripts without a window; shots and WAVs go to target/dj"
	@echo "make repl                 drive the app one line at a time"
	@echo "make map                  list every control and key"
	@echo "make bless                approve how the scripts' screenshots look now"
	@echo "make fuzz [SEED= STEPS=]  use the app at random"

run:
	cargo run --release -p app -- $(MUSIC)

check:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets
	cargo test --workspace

test:
	cargo test --workspace

dj:
	cargo run -q -p cli -- run $(SCRIPT)

repl:
	cargo run -q -p cli -- run -

map:
	cargo run -q -p cli -- map

bless:
	cargo run -q -p cli -- run --bless $(SCRIPTS)

fuzz:
	cargo run -q -p cli -- fuzz $(SEED) $(STEPS)
