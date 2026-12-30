# Developer and CI tasks for topnetio. Run `make` (or `make help`) for the list.
# Written for GNU Make 3.81+, the version macOS ships.

CARGO    ?= cargo
DOCKER   ?= docker
ESTATE   ?= examples/estate/topnet.toml
OUT      ?= .topnet/out
ARGS     ?=

SITE_IMAGE ?= topnetio-site
SITE_OUT   ?= target/site
SITE_DEV   ?= topnetio-site-dev
DOC_DIR    := target/doc

# Same flags CI uses, so `make check` locally means CI's rust job will pass.
LOCKED := --locked

.DEFAULT_GOAL := help
.PHONY: help build release run install validate render compose-config golden \
        fmt fmt-check clippy test doc doc-open deny shellcheck package features \
        check ci image-site smoke smoke-packages release-yml packages \
        site site-dev site-sync serve-site clean

help: ## List the targets
	@grep -E '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) \
	  | awk 'BEGIN {FS = ":.*## "}; {printf "  %-12s %s\n", $$1, $$2}'
	@echo
	@echo "Variables: ESTATE=$(ESTATE)  ARGS='...'  DOCKER=$(DOCKER)"

# --- build and run -----------------------------------------------------------

build: ## Build the workspace (debug)
	$(CARGO) build --workspace $(LOCKED)

release: ## Build the topnet binary (release)
	$(CARGO) build -p topnet --release $(LOCKED)

run: ## Run topnet with ARGS, e.g. make run ARGS="-c my/topnet.toml validate"
	$(CARGO) run -q -p topnet $(LOCKED) -- $(ARGS)

install: ## Install topnet into ~/.cargo/bin
	$(CARGO) install --path crates/topnet $(LOCKED)

validate: ## Validate the estate at ESTATE (default: the example estate)
	$(CARGO) run -q -p topnet $(LOCKED) -- -c $(ESTATE) validate

render: ## Render the estate at ESTATE into OUT (default: .topnet/out)
	$(CARGO) run -q -p topnet $(LOCKED) -- -c $(ESTATE) render --out $(OUT)

compose-config: ## Check every rendered compose file with docker compose (run render first)
	DOCKER=$(DOCKER) sh scripts/compose-config.sh $(OUT)

golden: ## Regenerate the compiler's golden files after an intended change
	TOPNET_UPDATE_GOLDEN=1 $(CARGO) test -q -p topnet-core $(LOCKED) --test render
	@git status --short crates/topnet-core/tests/golden

# --- checks (mirror .github/workflows/ci.yml) --------------------------------

fmt: ## Format all Rust code
	$(CARGO) fmt --all

fmt-check: ## Check formatting without changing files
	$(CARGO) fmt --all -- --check

clippy: ## Lint, warnings are errors
	$(CARGO) clippy --workspace --all-targets --all-features $(LOCKED) -- -D warnings

test: ## Run all tests
	$(CARGO) test --workspace --all-features $(LOCKED)

doc: ## Build the API docs plus the crate index page into target/doc
	RUSTDOCFLAGS="-D warnings" $(CARGO) doc --workspace --exclude topnet-site --all-features --no-deps $(LOCKED) --document-private-items
	sh scripts/docs-index.sh $(DOC_DIR)

doc-open: doc ## Build the API docs and open the index
	@open $(DOC_DIR)/index.html 2>/dev/null || xdg-open $(DOC_DIR)/index.html

site: ## Build topnetio.com from docs/ into SITE_OUT (default: target/site)
	$(CARGO) run -q -p topnet-site $(LOCKED) -- build --out $(SITE_OUT)

deny: ## Check licenses, advisories and sources (needs cargo-deny)
	@command -v cargo-deny >/dev/null || { echo "cargo-deny not found: cargo install --locked cargo-deny" >&2; exit 1; }
	$(CARGO) deny check

shellcheck: ## Lint the shell scripts (needs shellcheck)
	@command -v shellcheck >/dev/null || { echo "shellcheck not found: brew install shellcheck" >&2; exit 1; }
	shellcheck scripts/*.sh

package: ## Package every crate as crates.io would, and build the packages
	$(CARGO) package --workspace $(LOCKED)

features: ## Build each library feature on its own (needs cargo-hack)
	@command -v cargo-hack >/dev/null || { echo "cargo-hack not found: cargo install --locked cargo-hack" >&2; exit 1; }
	$(CARGO) hack check -p topnet-secrets -p topnet-providers --each-feature --no-dev-deps $(LOCKED)

check: fmt-check clippy test doc ## Everything CI's rust job runs

ci: check package features deny shellcheck render compose-config image-site smoke ## Everything CI runs, except smoke-packages (needs Docker)

# --- images ------------------------------------------------------------------

image-site: ## Build the image for topnetio.com and docs.topnetio.com
	$(DOCKER) build -f site/Dockerfile -t $(SITE_IMAGE) .

smoke: ## Run the site image and check both hostnames (build it first)
	DOCKER=$(DOCKER) sh scripts/smoke-images.sh $(SITE_IMAGE)

serve-site: image-site ## Serve the site image on http://127.0.0.1:8080
	$(DOCKER) run --rm -p 127.0.0.1:8080:8080 $(SITE_IMAGE)

# Files are copied in with `docker cp`, not bind-mounted: Docker Desktop can't
# always share folders on external drives (/Volumes/...).
site-dev: site ## Serve SITE_OUT on http://127.0.0.1:8080 with production headers; `make site-sync` in another terminal pushes edits
	@$(DOCKER) rm -f $(SITE_DEV) >/dev/null 2>&1 || true
	$(DOCKER) create --rm --name $(SITE_DEV) -p 127.0.0.1:8080:8080 docker.io/nginxinc/nginx-unprivileged:stable-alpine >/dev/null
	$(DOCKER) cp site/nginx.conf $(SITE_DEV):/etc/nginx/conf.d/default.conf
	$(DOCKER) cp $(SITE_OUT)/. $(SITE_DEV):/usr/share/nginx/site
	$(DOCKER) start -a $(SITE_DEV)

site-sync: site ## Rebuild the site and copy it into the running `make site-dev` container
	$(DOCKER) cp $(SITE_OUT)/. $(SITE_DEV):/usr/share/nginx/site

# --- release -----------------------------------------------------------------

BIN_DIR ?= target/pkg/bin
VERSION ?= $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)

release-yml: ## Regenerate dist's release.yml after editing dist-workspace.toml
	@# allow-dirty = ["ci"] makes `dist generate` skip release.yml, so drop it
	@# for this one run and put it back even if generate fails.
	sed -i.bak '/^allow-dirty = /d' dist-workspace.toml
	dist generate; rc=$$?; mv dist-workspace.toml.bak dist-workspace.toml; exit $$rc
	@# dist 0.34.0 writes `uses: $$/...` for local jobs; GitHub needs `./...`.
	sed -i.bak 's#uses: \$$/.github/workflows/#uses: ./.github/workflows/#' .github/workflows/release.yml
	rm -f .github/workflows/release.yml.bak
	@# Plan on pull requests only when the release setup changes.
	perl -0pi -e 's/^on:\n  pull_request:\n/on:\n  pull_request:\n    paths: [dist-workspace.toml, Cargo.toml, ".github\/workflows\/**"]\n/m' .github/workflows/release.yml
	@# host uploads artifacts-dist-manifest, then downloads artifacts-* in the
	@# same job, which can fail with "No artifacts found for ID" (v0.1.0 did).
	@# Download only the build artifacts and copy the manifest in from disk.
	perl -0pi -e 's/(name: "Download GitHub Artifacts"\n(?:.*\n)*?\s+pattern: )artifacts-\*/$${1}artifacts-build-*/; s/(\n( +)rm -f artifacts\/\*-dist-manifest\.json\n)/$$1$$2cp dist-manifest.json artifacts\/\n/' .github/workflows/release.yml
	dist plan >/dev/null

packages: ## Build .rpm/.deb from BIN_DIR/{amd64,arm64}/topnet into target/pkg/out
	DOCKER=$(DOCKER) sh scripts/package-linux.sh $(VERSION) $(BIN_DIR) target/pkg/out

MUSL_TARGET ?= $(shell uname -m | sed 's/^arm64$$/aarch64/')-unknown-linux-musl

smoke-packages: ## Build the .rpm, .deb and CLI image, and install each from a local test repo (Linux only)
	$(CARGO) build -p topnet --target $(MUSL_TARGET) $(LOCKED)
	DOCKER=$(DOCKER) sh scripts/smoke-packages.sh target/$(MUSL_TARGET)/debug/topnet

# --- housekeeping ------------------------------------------------------------

clean: ## Remove build output and rendered estates
	$(CARGO) clean
	rm -rf .topnet
