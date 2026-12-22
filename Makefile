E2E ?= $(wildcard crates/cli/scripts/*.dj)
SEED ?= $(shell date +%s)
STEPS ?= 2000
DJ := cargo run -q -p cli --

.PHONY: help run check e2e bless screenshot fuzz bench

help:
	@echo "make run [MUSIC=folder]   open the app"
	@echo "make check                everything that must pass: format, lints, tests, e2e"
	@echo "make e2e [E2E=script]     only the end-to-end scripts; what they saw and heard is in target/dj"
	@echo "make bless [E2E=script]   approve how they look now"
	@echo "make screenshot           retake the picture in the README"
	@echo "make fuzz [SEED= STEPS=]  use the app at random"
	@echo "make bench                time loading, mixing and drawing"
	@echo
	@echo "To drive the app by hand, without a window: $(DJ) repl"

run:
	cargo run --release -p app -- $(MUSIC)

check:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets
	cargo test --workspace

e2e:
	$(DJ) check $(E2E)

bless:
	$(DJ) bless $(E2E)

screenshot:
	$(DJ) bless crates/cli/scripts/readme.dj

fuzz:
	$(DJ) fuzz $(SEED) $(STEPS)

bench:
	cargo run -q --release -p cli -- bench
