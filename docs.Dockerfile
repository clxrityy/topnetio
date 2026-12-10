# docs.topnetio.com: the guide (mdBook, from docs/) at /, and the Rust API docs
# at /api/. Build context: repository root.
FROM docker.io/library/rust:1.99.1-bookworm AS build
WORKDIR /src
# Its own layer, so changing the guide or the code doesn't reinstall mdBook.
RUN cargo install mdbook --locked --version 0.5.4
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates ./crates
COPY scripts/docs-index.sh ./scripts/docs-index.sh
ENV RUSTDOCFLAGS="-D warnings"
RUN cargo doc --workspace --all-features --no-deps --locked --document-private-items \
    && sh scripts/docs-index.sh target/doc
COPY docs ./docs
RUN mdbook build docs --dest-dir /out \
    && rm -f /out/book.toml \
    && cp -R target/doc /out/api

FROM docker.io/nginxinc/nginx-unprivileged:stable-alpine
COPY site/nginx-docs.conf /etc/nginx/conf.d/default.conf
COPY --from=build /out/ /usr/share/nginx/html/
EXPOSE 8080
