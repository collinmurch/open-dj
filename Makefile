E2E ?= $(wildcard crates/cli/scripts/*.dj)
SEED ?= $(shell date +%s)
STEPS ?= 2000
DJ := cargo run -q -p cli --

.PHONY: help run release check e2e bless mix screenshot fuzz bench

help:
	@echo "make run [MUSIC=folder] [MIX=file]  open the app, and perform a mix"
	@echo "make release [MUSIC=] [MIX=]  the same, fully optimised: slow to build, best for real use"
	@echo "make check                everything that must pass: format, lints, tests, e2e"
	@echo "make e2e [E2E=script]     only the end-to-end scripts; what they saw and heard is in target/dj"
	@echo "make bless [E2E=script]   approve how they look now"
	@echo "make screenshot           retake the picture in the README"
	@echo "make mix MIX=file MUSIC=folder [RECORDING=file START=seconds]"
	@echo "                          hear a mix in target/dj/mix, and compare it with a recording"
	@echo "make fuzz [SEED= STEPS=]  use the app at random"
	@echo "make bench                time loading, mixing and drawing"
	@echo
	@echo "To drive the app by hand, without a window: $(DJ) repl"

run:
	cargo run --bin open-dj -- $(if $(MUSIC),"$(MUSIC)") $(if $(MIX),"$(MIX)")

release:
	cargo run --release -p app -- $(if $(MUSIC),"$(MUSIC)") $(if $(MIX),"$(MIX)")

# Only `tests` folders hold tests. macOS inspects every new program, so empty ones are not free.
check:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets
	cargo test --workspace --test '*'

e2e:
	$(DJ) check $(E2E)

bless:
	$(DJ) bless $(E2E)

screenshot:
	$(DJ) bless crates/cli/scripts/readme.dj

mix:
	$(DJ) mix "$(MIX)" "$(MUSIC)" $(if $(RECORDING),"$(RECORDING)" $(or $(START),0))

fuzz:
	$(DJ) fuzz $(SEED) $(STEPS)

bench:
	$(DJ) bench
