# Build image: Linux host toolchain plus the MinGW cross compiler for the Windows target.
# The Rust version must match rust-toolchain.toml.
FROM rust:1.100.1-trixie

RUN apt-get update \
    && apt-get install -y --no-install-recommends gcc-mingw-w64-x86-64 \
    && rm -rf /var/lib/apt/lists/*

RUN rustup component add clippy rustfmt \
    && rustup target add x86_64-pc-windows-gnu

# Build artifacts live in a volume (fast); the build service copies only the .exe to the project.
ENV CARGO_TARGET_DIR=/cargo-target

WORKDIR /work
