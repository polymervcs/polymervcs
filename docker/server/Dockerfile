FROM rust:1-alpine AS builder
WORKDIR /

RUN apk update
RUN apk add curl musl-dev pkgconf dbus-dev

RUN rustup target add x86_64-unknown-linux-musl
RUN rustup target add wasm32-unknown-unknown

COPY --from=root /docker/server/Cargo.toml ./Cargo.toml
RUN USER=root cargo new --bin common
RUN USER=root cargo new --bin server
COPY --from=root /common/Cargo.toml ./common/Cargo.toml
COPY --from=root /server/Cargo.toml ./server/Cargo.toml
RUN cargo build --release
RUN rm ./common/src/*.rs
RUN rm ./server/src/*.rs
COPY --from=root /common/src common/src
COPY --from=root /server/src server/src

# Build API Server
RUN cargo build -p server --release 

# Create containter
FROM alpine:latest AS runtime
RUN rm -rf /var/lib/apt/lists/*

COPY --from=builder /target/release/server .
EXPOSE 3000
CMD ["./server"]
