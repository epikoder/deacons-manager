FROM rust:1.95-slim AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations
COPY assets ./assets
COPY themes ./themes
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=build /app/target/release/prep50-books /usr/local/bin/prep50-books
ENV BIND=0.0.0.0:8090
EXPOSE 8090
CMD ["prep50-books"]
