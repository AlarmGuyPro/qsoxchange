FROM rust:1-slim AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock* ./
COPY src ./src
RUN cargo build --release

FROM debian:stable-slim
COPY --from=build /src/target/release/qsoxchange-lightning /usr/local/bin/qsoxchange-lightning
# Nothing is written: the strikes are kept in memory for 15 minutes only.
ENV QSOX_STRIKES_ADDR=0.0.0.0:8081
EXPOSE 8081
USER nobody
CMD ["qsoxchange-lightning"]
