# Server di stanze FilmParty: build multi-stage, immagine minima.
FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
RUN cargo build --release -p filmparty

FROM debian:bookworm-slim
RUN useradd --system --no-create-home filmparty
COPY --from=build /src/target/release/filmparty /usr/local/bin/filmparty
ENV PORT=8080
EXPOSE 8080
USER filmparty
CMD ["filmparty"]
