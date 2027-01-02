# Everything a build needs, so that any machine with Docker builds the same site.
FROM node:24-bookworm-slim AS node

FROM rust:1.100-bookworm
COPY --from=node /usr/local /usr/local/node
ENV PATH="/usr/local/node/bin:${PATH}"
RUN rustup target add wasm32-unknown-unknown && rustup component add clippy rustfmt \
    # The same version as the wasm-bindgen crate in Cargo.lock; the two refuse to work together otherwise.
    && cargo install --locked wasm-bindgen-cli --version 0.2.131
# clang, cmake and ninja-build are only for bench/encoders, which compares encoders written in C and C++. AVIF's needs nasm.
RUN apt-get update && apt-get install -y --no-install-recommends clang cmake nasm ninja-build \
    && rm -rf /var/lib/apt/lists/*
