# Build stage for the Rust dynamic module
FROM rust:1.83-bookworm AS builder

# Install clang for bindgen
RUN apt-get update && apt-get install -y clang libclang-dev && rm -rf /var/lib/apt/lists/*

WORKDIR /build

# Copy manifests first for better caching
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/lib.rs
RUN cargo fetch
RUN rm -rf src

# Copy source and build
COPY src ./src
RUN cargo build --release

# Final image with Envoy and our module
FROM envoyproxy/envoy:v1.37.0

ENV ENVOY_DYNAMIC_MODULES_SEARCH_PATH=/usr/local/lib/envoy-modules

RUN mkdir -p /usr/local/lib/envoy-modules

COPY --from=builder /build/target/release/libenvoy_filter.so /usr/local/lib/envoy-modules/libenvoy_filter.so
