# Puppet MK build & release. Builds run on the machine of the target OS (CLAUDE.md §4):
# macOS on a Mac, Windows on a Windows box (Git Bash + make). Linux builds are deferred.
#
#   make dev               run the desktop app with hot reload
#   make stop              kill a leftover `make dev` (frees port 1420)
#   make clean             delete build output, node_modules and lock files (next install re-resolves)
#   make test              Rust tests + frontend type-check/build
#   make build             bundle for the current OS
#   make cert              (macOS, once) create the stable self-signed signing identity
#   make updater-key       (once) create the key that signs updates
#   make release X.Y.Z     tag, build and publish to $(RELEASE_REPO)

SHELL        := bash
.SHELLFLAGS  := -euo pipefail -c
REPO         := danillo-ao/puppet-mk
RELEASE_REPO := danillo-ao/puppet-mk-releases
DESKTOP      := apps/desktop
SIGNING_ID   ?= Puppet MK Self-Signed
SIGNING_DIR  := $(HOME)/.puppet-mk-signing
UPDATER_KEY  ?= $(HOME)/.tauri/puppet-mk-updater.key
# Key content, not path: on Windows the Git Bash path means nothing to the native Tauri CLI.
SIGN_UPDATES  = TAURI_SIGNING_PRIVATE_KEY="$$(cat "$(UPDATER_KEY)")" TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""
UPDATES_DIR   = target/release/updater/$(VERSION)

# Windows sets OS=Windows_NT in every shell; uname only exists inside Git Bash.
ifeq ($(OS),Windows_NT)
  ifeq ($(MSYSTEM),)
    $(error On Windows, run make from Git Bash: the recipes need bash, and cmd/PowerShell fall back to cmd.exe)
  endif
  UNAME := Windows
else
  UNAME := $(shell uname -s)
endif
TRIPLE  = $(shell rustc --print host-tuple)
ifeq ($(UNAME),Darwin)
  PLATFORM := macos
  BUNDLES := app,dmg
  ARTIFACTS = target/release/bundle/dmg/*_$(VERSION)_*.dmg
  UPDATE_BUNDLE = target/release/bundle/macos/*.app.tar.gz
else ifeq ($(UNAME),Windows)
  PLATFORM := windows
  BUNDLES := nsis
  ARTIFACTS = target/release/bundle/nsis/*_$(VERSION)_*-setup.exe
  UPDATE_BUNDLE = target/release/bundle/nsis/*_$(VERSION)_*-setup.exe
  EXE := .exe
else
  PLATFORM := linux
endif

# `make release 1.2.3`: take the version from the second goal and keep make from building it.
ifeq (release,$(firstword $(MAKECMDGOALS)))
  VERSION := $(word 2,$(MAKECMDGOALS))
  ifneq ($(VERSION),)
    $(eval $(VERSION):;@:)
  endif
endif

.PHONY: install dev stop clean test sidecar build cert updater-key release guard-os

# Frozen when the lockfile exists; after `make clean` this resolves a new one.
install:
	pnpm --dir $(DESKTOP) install $(if $(wildcard $(DESKTOP)/pnpm-lock.yaml),--frozen-lockfile)

# Tauri bundles puppet-mkd as a sidecar; it must exist as binaries/puppet-mkd-<target-triple>.
sidecar:
	cargo build -p puppet-mkd $(if $(DEBUG),,--release)
	mkdir -p $(DESKTOP)/src-tauri/binaries
	cp target/$(if $(DEBUG),debug,release)/puppet-mkd$(EXE) $(DESKTOP)/src-tauri/binaries/puppet-mkd-$(TRIPLE)$(EXE)

dev: install
	$(MAKE) sidecar DEBUG=1
	pnpm --dir $(DESKTOP) tauri dev

# Kill a leftover `make dev`: the Vite server on 1420 and the debug app + sidecar (never the installed app).
stop:
ifeq ($(PLATFORM),windows)
	powershell -NoProfile -Command "Get-NetTCPConnection -LocalPort 1420 -State Listen -EA 0 | ForEach-Object { Stop-Process -Id $$_.OwningProcess -Force }; Get-Process puppet-mk,puppet-mkd -EA 0 | ? Path -like '*\target\debug\*' | Stop-Process -Force"
else
	@lsof -ti tcp:1420 -sTCP:LISTEN | xargs kill 2>/dev/null || true
	@pkill -f 'target/debug/puppet-mk' || true
endif

clean:
	rm -rf target Cargo.lock $(DESKTOP)/dist $(DESKTOP)/node_modules $(DESKTOP)/pnpm-lock.yaml \
	  $(DESKTOP)/src-tauri/binaries $(DESKTOP)/src-tauri/gen/schemas

test: install
	$(MAKE) sidecar DEBUG=1
	cargo test --workspace
	pnpm --dir $(DESKTOP) build

guard-os:
	@if [ "$(PLATFORM)" = linux ]; then echo "Linux builds are deferred for now." >&2; exit 1; fi

# VERSION_OVERRIDE lets `release` stamp the version without editing tracked files.
build: guard-os install sidecar
	@[ -f "$(UPDATER_KEY)" ] || \
	  { echo "Updater key $(UPDATER_KEY) not found. Run 'make updater-key' once, or copy it from the other build machine." >&2; exit 1; }
ifeq ($(PLATFORM),macos)
	@security find-identity -v -p codesigning | grep -q "$(SIGNING_ID)" || \
	  { echo "Signing identity '$(SIGNING_ID)' not found. Run 'make cert' once." >&2; exit 1; }
	$(SIGN_UPDATES) APPLE_SIGNING_IDENTITY="$(SIGNING_ID)" pnpm --dir $(DESKTOP) tauri build --bundles $(BUNDLES) \
	  $(if $(VERSION_OVERRIDE),--config '{"version":"$(VERSION_OVERRIDE)"}')
else
	$(SIGN_UPDATES) pnpm --dir $(DESKTOP) tauri build --bundles $(BUNDLES) \
	  $(if $(VERSION_OVERRIDE),--config '{"version":"$(VERSION_OVERRIDE)"}')
endif

# macOS ties Accessibility permission to the signing identity. Every build must use the same
# one, so create it once and back up $(SIGNING_DIR)/identity.p12 (needed on a new Mac).
cert:
	@[ "$(PLATFORM)" = macos ] || { echo "cert is macOS only" >&2; exit 1; }
	@if security find-identity -v -p codesigning | grep -q "$(SIGNING_ID)"; then \
	  echo "'$(SIGNING_ID)' already in the keychain."; exit 0; fi; \
	mkdir -p "$(SIGNING_DIR)" && chmod 700 "$(SIGNING_DIR)" && cd "$(SIGNING_DIR)" && \
	/usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -subj "/CN=$(SIGNING_ID)" \
	  -keyout key.pem -out cert.pem \
	  -addext "keyUsage=critical,digitalSignature" -addext "extendedKeyUsage=critical,codeSigning" && \
	/usr/bin/openssl pkcs12 -export -inkey key.pem -in cert.pem -out identity.p12 -passout pass:puppet-mk && \
	security import identity.p12 -k "$$HOME/Library/Keychains/login.keychain-db" -P puppet-mk -T /usr/bin/codesign && \
	security add-trusted-cert -p codeSign -k "$$HOME/Library/Keychains/login.keychain-db" cert.pem && \
	rm key.pem && echo "Created '$(SIGNING_ID)'. Back up $(SIGNING_DIR)/identity.p12 (password: puppet-mk)."

# Installed copies only accept updates signed with this key (its public half is
# plugins.updater.pubkey in tauri.conf.json). Back it up and copy it to every build machine:
# losing it means no installed copy can ever update again.
updater-key: install
	@if [ -f "$(UPDATER_KEY)" ]; then echo "$(UPDATER_KEY) already exists."; exit 0; fi; \
	mkdir -p "$$(dirname "$(UPDATER_KEY)")" && \
	pnpm --dir $(DESKTOP) tauri signer generate --ci -w "$(UPDATER_KEY)" && \
	echo "Set plugins.updater.pubkey in $(DESKTOP)/src-tauri/tauri.conf.json to:" && cat "$(UPDATER_KEY).pub"

# CLAUDE.md §5.1. Re-running for an existing version skips tagging and re-uploads (--clobber).
release: guard-os
	@[[ "$(VERSION)" =~ ^[0-9]+\.[0-9]+\.[0-9]+$$ ]] || { echo "usage: make release X.Y.Z" >&2; exit 1; }
	@if git rev-parse -q --verify "refs/tags/v$(VERSION)" >/dev/null; then \
	  echo "Tag v$(VERSION) exists, skipping."; \
	else \
	  git tag -a "v$(VERSION)" -m "Puppet MK v$(VERSION)" && git push origin "v$(VERSION)"; \
	fi
	@if [ "$$(gh repo view $(RELEASE_REPO) --json isEmpty -q .isEmpty)" = true ]; then \
	  echo "Seeding empty $(RELEASE_REPO) with a README so it can hold releases."; \
	  gh api -X PUT "repos/$(RELEASE_REPO)/contents/README.md" -f message="chore: init releases" \
	    -f content="$$(printf '# Puppet MK releases\n\nDownloads for [Puppet MK](https://github.com/$(REPO)).\n' | base64)" >/dev/null; \
	fi
	@gh release view "v$(VERSION)" -R $(RELEASE_REPO) >/dev/null 2>&1 || \
	  gh release create "v$(VERSION)" -R $(RELEASE_REPO) --title "Puppet MK v$(VERSION)" \
	    --notes "Puppet MK v$(VERSION). Source: https://github.com/$(REPO)/releases/tag/v$(VERSION)"
	$(MAKE) build VERSION_OVERRIDE=$(VERSION)
	@# The app polls releases/latest/download/latest.json; each OS merges its entry into it (spec 6).
	mkdir -p $(UPDATES_DIR)
	gh release download "v$(VERSION)" -R $(RELEASE_REPO) -p latest.json -D $(UPDATES_DIR) --clobber 2>/dev/null || true
	node scripts/updater-manifest.mjs $(VERSION) $(TRIPLE) $(RELEASE_REPO) $(UPDATES_DIR) $(UPDATE_BUNDLE)
	gh release upload "v$(VERSION)" $(ARTIFACTS) $(UPDATES_DIR)/* -R $(RELEASE_REPO) --clobber
