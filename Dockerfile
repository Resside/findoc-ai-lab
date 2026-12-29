FROM rust:1.89-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src src
COPY web web
RUN cargo build --locked --release

FROM debian:bookworm-slim
WORKDIR /app
COPY --from=build /app/target/release/findoc /usr/local/bin/findoc
COPY data data
ENV FINDOC_BIND=0.0.0.0:8080
USER 65534:65534
EXPOSE 8080
ENTRYPOINT ["findoc"]
CMD ["serve"]
