# Developer and CI tasks for topnetio. Run `make` (or `make help`) for the list.
# Written for GNU Make 3.81+, the version macOS ships.

CARGO    ?= cargo
DOCKER   ?= docker
ESTATE   ?= examples/estate/topnet.toml
ARGS     ?=

SITE_IMAGE ?= topnetio-site
DOCS_IMAGE ?= topnetio-docs
DOC_DIR    := target/doc

# Same flags CI uses, so `make check` locally means CI's rust job will pass.
LOCKED := --locked

.DEFAULT_GOAL := help
.PHONY: help build release run install validate \
        fmt fmt-check clippy test doc doc-open deny shellcheck \
        check ci images image-site image-docs smoke \
        serve-site serve-docs clean

help: ## List the targets
	@grep -E '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) \
	  | awk 'BEGIN {FS = ":.*## "}; {printf "  %-12s %s\n", $$1, $$2}'
	@echo
	@echo "Variables: ESTATE=$(ESTATE)  ARGS='...'  DOCKER=$(DOCKER)"

# --- build and run -----------------------------------------------------------

build: ## Build the workspace (debug)
	$(CARGO) build --workspace $(LOCKED)

release: ## Build the topnet binary (release)
	$(CARGO) build -p topnet-cli --release $(LOCKED)

run: ## Run topnet with ARGS, e.g. make run ARGS="-c my/topnet.toml validate"
	$(CARGO) run -q -p topnet-cli $(LOCKED) -- $(ARGS)

install: ## Install topnet into ~/.cargo/bin
	$(CARGO) install --path crates/topnet-cli $(LOCKED)

validate: ## Validate the estate at ESTATE (default: the example estate)
	$(CARGO) run -q -p topnet-cli $(LOCKED) -- -c $(ESTATE) validate

# --- checks (mirror .github/workflows/ci.yml) --------------------------------

fmt: ## Format all Rust code
	$(CARGO) fmt --all

fmt-check: ## Check formatting without changing files
	$(CARGO) fmt --all -- --check

clippy: ## Lint, warnings are errors
	$(CARGO) clippy --workspace --all-targets $(LOCKED) -- -D warnings

test: ## Run all tests
	$(CARGO) test --workspace $(LOCKED)

doc: ## Build the API docs plus the crate index page into target/doc
	RUSTDOCFLAGS="-D warnings" $(CARGO) doc --workspace --no-deps $(LOCKED) --document-private-items
	sh scripts/docs-index.sh $(DOC_DIR)

doc-open: doc ## Build the API docs and open the index
	@open $(DOC_DIR)/index.html 2>/dev/null || xdg-open $(DOC_DIR)/index.html

deny: ## Check licenses, advisories and sources (needs cargo-deny)
	@command -v cargo-deny >/dev/null || { echo "cargo-deny not found: cargo install --locked cargo-deny" >&2; exit 1; }
	$(CARGO) deny check

shellcheck: ## Lint the shell scripts (needs shellcheck)
	@command -v shellcheck >/dev/null || { echo "shellcheck not found: brew install shellcheck" >&2; exit 1; }
	shellcheck scripts/*.sh

check: fmt-check clippy test doc ## Everything CI's rust job runs

ci: check deny shellcheck images smoke ## Everything CI runs (needs Docker)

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

serve-docs: image-docs ## Serve the docs image on http://127.0.0.1:8081
	$(DOCKER) run --rm -p 127.0.0.1:8081:8080 $(DOCS_IMAGE)

# --- housekeeping ------------------------------------------------------------

clean: ## Remove build output and rendered estates
	$(CARGO) clean
	rm -rf .topnet
