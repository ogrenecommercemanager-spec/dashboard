FROM rust:1-bookworm AS builder
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked

FROM debian:bookworm-slim
COPY --from=builder /build/target/release/oem-production-probe /usr/local/bin/oem-production-probe
USER 65532:65532
EXPOSE 8080
CMD ["/usr/local/bin/oem-production-probe"]
