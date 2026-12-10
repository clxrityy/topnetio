# Developer and CI tasks for topnetio. Run `make` (or `make help`) for the list.
# Written for GNU Make 3.81+, the version macOS ships.

CARGO    ?= cargo
DOCKER   ?= docker
ESTATE   ?= examples/estate/topnet.toml
OUT      ?= .topnet/out
ARGS     ?=

SITE_IMAGE ?= topnetio-site
DOCS_IMAGE ?= topnetio-docs
DOC_DIR    := target/doc

# Same flags CI uses, so `make check` locally means CI's rust job will pass.
LOCKED := --locked

.DEFAULT_GOAL := help
.PHONY: help build release run install validate render compose-config golden \
        fmt fmt-check clippy test doc doc-open deny shellcheck package features \
        check ci images image-site image-docs smoke release-yml packages \
        serve-site serve-docs site-dev book book-serve clean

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
	RUSTDOCFLAGS="-D warnings" $(CARGO) doc --workspace --all-features --no-deps $(LOCKED) --document-private-items
	sh scripts/docs-index.sh $(DOC_DIR)

doc-open: doc ## Build the API docs and open the index
	@open $(DOC_DIR)/index.html 2>/dev/null || xdg-open $(DOC_DIR)/index.html

book: ## Build the guide in docs/ into target/book (needs mdbook)
	@command -v mdbook >/dev/null || { echo "mdbook not found: cargo install --locked mdbook" >&2; exit 1; }
	mdbook build docs

book-serve: ## Preview the guide with live reload on http://127.0.0.1:3000 (needs mdbook)
	@command -v mdbook >/dev/null || { echo "mdbook not found: cargo install --locked mdbook" >&2; exit 1; }
	mdbook serve docs --open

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

ci: check package features deny shellcheck render compose-config images smoke ## Everything CI runs (needs Docker)

# --- images ------------------------------------------------------------------

image-site: ## Build the topnetio.com landing page image
	$(DOCKER) build -t $(SITE_IMAGE) site

image-docs: ## Build the docs.topnetio.com image
	$(DOCKER) build -f docs.Dockerfile -t $(DOCS_IMAGE) .

images: image-site image-docs ## Build both images

smoke: ## Run both images and check they serve pages (build them first)
	DOCKER=$(DOCKER) sh scripts/smoke-images.sh $(SITE_IMAGE) $(DOCS_IMAGE)

serve-site: image-site ## Serve the landing page on http://127.0.0.1:8080
	$(DOCKER) run --rm -p 127.0.0.1:8080:8080 $(SITE_IMAGE)

site-dev: ## Serve site/public live (edit, then refresh) on http://127.0.0.1:8080, with production headers
	$(DOCKER) run --rm -p 127.0.0.1:8080:8080 \
	  -v "$(CURDIR)/site/public:/usr/share/nginx/html:ro" \
	  -v "$(CURDIR)/site/nginx.conf:/etc/nginx/conf.d/default.conf:ro" \
	  docker.io/nginxinc/nginx-unprivileged:stable-alpine

serve-docs: image-docs ## Serve the docs image on http://127.0.0.1:8081
	$(DOCKER) run --rm -p 127.0.0.1:8081:8080 $(DOCS_IMAGE)

# --- release -----------------------------------------------------------------

BIN_DIR ?= target/pkg/bin
VERSION ?= $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)

release-yml: ## Regenerate dist's release.yml after editing dist-workspace.toml
	dist generate
	@# dist 0.34.0 writes `uses: $$/...` for local jobs; GitHub needs `./...`.
	sed -i.bak 's#uses: \$$/.github/workflows/#uses: ./.github/workflows/#' .github/workflows/release.yml
	rm -f .github/workflows/release.yml.bak
	@# Plan on pull requests only when the release setup changes.
	perl -0pi -e 's/^on:\n  pull_request:\n/on:\n  pull_request:\n    paths: [dist-workspace.toml, Cargo.toml, ".github\/workflows\/**"]\n/m' .github/workflows/release.yml
	dist plan >/dev/null

packages: ## Build .rpm/.deb from BIN_DIR/{amd64,arm64}/topnet into target/pkg/out
	DOCKER=$(DOCKER) sh scripts/package-linux.sh $(VERSION) $(BIN_DIR) target/pkg/out

# --- housekeeping ------------------------------------------------------------

clean: ## Remove build output and rendered estates
	$(CARGO) clean
	rm -rf .topnet
