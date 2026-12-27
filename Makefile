E2E ?= $(wildcard crates/cli/scripts/*.dj)
SEED ?= $(shell date +%s)
STEPS ?= 2000
DJ := cargo run -q -p cli --
APP := target/Open DJ.app
BUILT := target/release
BUNDLE := crates/app/assets/bundle

.PHONY: help worktree clean-worktrees run release app check e2e film bless mix screenshot fuzz bench

help:
	@echo "make worktree NAME=branch [FROM=main]  a checkout of its own in .worktrees, already mostly built"
	@echo "make clean-worktrees      remove those whose pull request is merged; needs gh"
	@echo "make run [MUSIC=folder] [MIX=file]  open the app, and load a mix"
	@echo "make release [MUSIC=] [MIX=]  the same, fully optimised: slow to build, best for real use"
	@echo "make app                  build Open DJ.app in target, to put in Applications"
	@echo "make check                everything that must pass: format, lints, tests, e2e"
	@echo "make e2e [E2E=script]     only the end-to-end scripts; what they saw and heard is in target/dj"
	@echo "make film [E2E=script]    the same, and a video of each with its sound; needs ffmpeg"
	@echo "make bless [E2E=script]   approve how they look now"
	@echo "make screenshot           retake the picture in the README"
	@echo "make mix MIX=file MUSIC=folder [RECORDING=file START=seconds]"
	@echo "                          hear a mix in target/dj/mix, and compare it with a recording"
	@echo "make fuzz [SEED= STEPS=]  use the app at random"
	@echo "make bench                time loading, mixing and drawing"
	@echo
	@echo "To drive the app by hand, without a window: $(DJ) repl"

# Beside the others, wherever this is run. The crates of others come from this checkout, in a moment, as
# the disk shares them. Ours do not: a test remembers where it was built, and would go on testing that.
worktree clean-worktrees: MAIN = $(patsubst %/.git,%,$(shell git rev-parse --path-format=absolute --git-common-dir))
worktree: TO = $(MAIN)/.worktrees/$(NAME)
worktree:
	@test -n "$(NAME)" || { echo "make worktree NAME=branch"; exit 1; }
	git worktree add -b "$(NAME)" "$(TO)" "$(or $(FROM),main)"
	@mkdir -p "$(TO)/target/debug/build"
	@for built in target/debug/build/*; do \
		test ! -d "$$built" || test -d "crates/$$(basename $$built)" \
			|| cp -cRp "$$built" "$(TO)/target/debug/build"; \
	done
	@echo "cd $(TO)"

# Merged is when a merged pull request ended at the very commit that is here, as a squash leaves no other
# trace. Git itself refuses to remove one with changes that are not committed.
clean-worktrees:
	@git worktree list --porcelain | sed -n 's|^worktree \($(MAIN)/.worktrees/.*\)|\1|p' | while read -r at; do \
		test "$$at" != "$(CURDIR)" || { echo "kept $$at: you are in it"; continue; }; \
		branch=$$(git -C "$$at" branch --show-current); \
		test -n "$$branch" || { echo "kept $$at: not on a branch"; continue; }; \
		merged=$$(gh pr list --state merged --head "$$branch" --json headRefOid --jq '.[].headRefOid') || exit 1; \
		echo "$$merged" | grep -qx "$$(git -C "$$at" rev-parse HEAD)" \
			|| { echo "kept $$at: not merged as it is here"; continue; }; \
		git worktree remove "$$at" || { echo "kept $$at"; continue; }; \
		git branch -q -D "$$branch"; \
		echo "removed $$at"; \
	done

run: BUILT := target/debug
run: APP := target/debug/Open DJ.app
run: target/icon.icns
	cargo build -p app
	$(bundle)
	$(open)

release: app
	$(open)

app: target/icon.icns
	cargo build --release -p app
	$(bundle)

# macOS calls an app by the name of its bundle, and one without by that of its file. The program is
# replaced whole, as the old one may still be running.
define bundle
	mkdir -p "$(APP)/Contents/MacOS" "$(APP)/Contents/Resources"
	install -S $(BUILT)/open-dj "$(APP)/Contents/MacOS/"
	cp $(BUNDLE)/Info.plist "$(APP)/Contents/"
	cp target/icon.icns "$(APP)/Contents/Resources/icon.icns"
	codesign --force --sign - "$(APP)"
endef

# A worktree, whose .git is a file, keeps what the app remembers to itself.
open = $(if $(wildcard .git/HEAD),,OPEN_DJ_DATA="$(CURDIR)/target/data") \
	"$(APP)/Contents/MacOS/open-dj" $(if $(MUSIC),"$(MUSIC)") $(if $(MIX),"$(MIX)")

# Drawn at every size that the system asks for.
target/icon.icns: $(BUNDLE)/icon.svg
	mkdir -p target/icon.iconset
	for size in 16 32 128 256 512; do \
		draw="sips -s format png $<"; \
		$$draw -z $$size $$size --out target/icon.iconset/icon_$${size}x$$size.png; \
		double=$$((size * 2)); \
		$$draw -z $$double $$double --out target/icon.iconset/icon_$${size}x$$size@2x.png; \
	done > /dev/null
	iconutil -c icns target/icon.iconset -o $@

# Only `tests` folders hold tests. macOS inspects every new program, so empty ones are not free.
check:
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
