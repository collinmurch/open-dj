E2E ?= $(wildcard crates/cli/scripts/*.dj)
SEED ?= $(shell date +%s)
STEPS ?= 2000
DJ := cargo run -q -p cli --
APP := target/Open DJ.app
BUNDLE := crates/app/assets/bundle

.PHONY: help run release app check e2e bless mix screenshot fuzz bench

help:
	@echo "make run [MUSIC=folder] [MIX=file]  open the app, and perform a mix"
	@echo "make release [MUSIC=] [MIX=]  the same, fully optimised: slow to build, best for real use"
	@echo "make app                  build Open DJ.app in target, to put in Applications"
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

# The icon is drawn at every size that the system asks for.
app:
	cargo build --release -p app
	mkdir -p "$(APP)/Contents/MacOS" "$(APP)/Contents/Resources" target/icon.iconset
	cp target/release/open-dj "$(APP)/Contents/MacOS/"
	cp $(BUNDLE)/Info.plist "$(APP)/Contents/"
	for size in 16 32 128 256 512; do \
		draw="sips -s format png $(BUNDLE)/icon.svg"; \
		$$draw -z $$size $$size --out target/icon.iconset/icon_$${size}x$$size.png; \
		double=$$((size * 2)); \
		$$draw -z $$double $$double --out target/icon.iconset/icon_$${size}x$$size@2x.png; \
	done > /dev/null
	iconutil -c icns target/icon.iconset -o "$(APP)/Contents/Resources/icon.icns"
	codesign --force --sign - "$(APP)"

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
