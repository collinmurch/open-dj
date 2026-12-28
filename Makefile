E2E ?= $(wildcard crates/cli/scripts/*.dj)
SEED ?= $(shell date +%s)
STEPS ?= 2000
DJ := cargo run -q -p cli --
APP := target/Open DJ.app
BUILT := target/release
BUNDLE := crates/app/assets/bundle

.PHONY: help run release app check e2e film bless mix screenshot fuzz bench

help:
	@echo "make run [MUSIC=folder] [MIX=file]  open the app, and load a mix"
	@echo "make release [MUSIC=] [MIX=]  the same, fully optimised, for real use"
	@echo "make app                  build target/Open DJ.app"
	@echo "make check                format, lints, tests and e2e"
	@echo "make e2e [E2E=script]     only the end-to-end scripts; output is in target/dj"
	@echo "make film [E2E=script]    the same, with a video of each; needs ffmpeg"
	@echo "make bless [E2E=script]   approve their current screenshots"
	@echo "make screenshot           retake the picture in the README"
	@echo "make mix MIX=file MUSIC=folder [RECORDING=file START=seconds]"
	@echo "                          render a mix to target/dj/mix, and compare it with a recording"
	@echo "make fuzz [SEED= STEPS=]  use the app at random"
	@echo "make bench                time loading, mixing and drawing"
	@echo
	@echo "To drive the app by hand, without a window: $(DJ) repl"

run: BUILT := target/debug
run: APP := target/debug/Open DJ.app
# `--workspace` shares its build with the tests.
run: target/icon.icns
	cargo build --workspace --bin open-dj
	$(bundle)
	$(open)

release: app
	$(open)

app: target/icon.icns
	cargo build --release -p app
	$(bundle)

# macOS names an app after its bundle. `install` replaces the program whole, as the old one may still be
# running.
define bundle
	mkdir -p "$(APP)/Contents/MacOS" "$(APP)/Contents/Resources"
	install -S $(BUILT)/open-dj "$(APP)/Contents/MacOS/"
	cp $(BUNDLE)/Info.plist "$(APP)/Contents/"
	cp target/icon.icns "$(APP)/Contents/Resources/icon.icns"
	codesign --force --sign - "$(APP)"
endef

# A worktree, where .git is a file, keeps its own app state.
open = $(if $(wildcard .git/HEAD),,OPEN_DJ_DATA="$(CURDIR)/target/data") \
	"$(APP)/Contents/MacOS/open-dj" $(if $(MUSIC),"$(MUSIC)") $(if $(MIX),"$(MIX)")

# Every size that macOS asks for.
target/icon.icns: $(BUNDLE)/icon.svg
	mkdir -p target/icon.iconset
	for size in 16 32 128 256 512; do \
		draw="sips -s format png $<"; \
		$$draw -z $$size $$size --out target/icon.iconset/icon_$${size}x$$size.png; \
		double=$$((size * 2)); \
		$$draw -z $$double $$double --out target/icon.iconset/icon_$${size}x$$size@2x.png; \
	done > /dev/null
	iconutil -c icns target/icon.iconset -o $@

# Cargo never deletes old builds, which grow to ten times the current one. Above this many megabytes, start
# again: a full build takes less than a minute.
MOST := 5000

# Only `tests` folders hold tests. Skip the rest, since macOS inspects every new program, even empty ones.
check:
	@size=$$(du -sm target/debug 2> /dev/null | cut -f 1); \
		if [ "$${size:-0}" -gt $(MOST) ]; then cargo clean --profile dev; fi
	cargo fmt --all --check
	cargo clippy --workspace --all-targets
	cargo test --workspace --test '*'

e2e:
	$(DJ) check $(E2E)

film:
	$(DJ) film $(E2E)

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
