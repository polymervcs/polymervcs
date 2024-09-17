FROM rust:1-alpine as builder
WORKDIR /

RUN apk update
RUN apk add curl musl-dev pkgconf dbus-dev
RUN rustup target add x86_64-unknown-linux-musl

# Cache cargo dependencies
COPY Cargo-Docker-Server.toml ./Cargo.toml
RUN USER=root cargo new --bin common
RUN USER=root cargo new --bin server
COPY common/Cargo.toml ./common/Cargo.toml
COPY server/Cargo.toml ./server/Cargo.toml
RUN cargo build --release
RUN rm ./common/src/*.rs
RUN rm ./server/src/*.rs

# Copy sources 
COPY common/src common/src
COPY server/src server/src

# Pre-build cleanup
RUN rm ./target/release/deps/server*

# Build Server
RUN cargo build -p server --release 

# Run tests
RUN cargo test --release --verbose

FROM alpine:latest
RUN rm -rf /var/lib/apt/lists/*
COPY --from=builder /target/release/server .
ENTRYPOINT [ "./server" ]