FROM rust:1.101-slim-trixie AS builder

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
# Build dependencies in their own layer. Remove the placeholder crate artifacts
# so copied source is always compiled, even when its timestamps are older.
RUN mkdir src \
    && printf 'fn main() {}\n' > src/main.rs \
    && printf '' > src/lib.rs \
    && cargo build --release --locked \
    && cargo clean --release --package reversirust
COPY src/ ./src/
RUN cargo build --release --locked

FROM gcr.io/distroless/cc-debian13:nonroot

WORKDIR /app
COPY --from=builder --chown=nonroot:nonroot /app/target/release/reversirust ./reversirust
COPY --chown=nonroot:nonroot public/ ./public/
ENV PORT=8080
EXPOSE 8080
CMD ["/app/reversirust"]
