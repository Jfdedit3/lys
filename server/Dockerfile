FROM rust:1-slim-trixie AS build
WORKDIR /lys
COPY Cargo.toml Cargo.lock ./
COPY migrations migrations
COPY web web
COPY src src
RUN cargo build --release --locked

FROM debian:trixie-slim
COPY --from=build /lys/target/release/lys-server /usr/local/bin/
USER nobody
ENV LYS_LISTEN=0.0.0.0:8787
EXPOSE 8787
CMD ["lys-server"]
