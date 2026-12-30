FROM rust:1-slim-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock icon.png ./
COPY crates ./crates
COPY ui ./ui
ENV CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_OPT_LEVEL=s
RUN cargo build --locked --release -p axxt

FROM debian:bookworm-slim
COPY --from=build /src/target/release/axxt /usr/local/bin/axxt
COPY LICENSE THIRD_PARTY.md /usr/share/doc/axxt/
COPY licenses/ /usr/share/doc/axxt/licenses/
RUN install -d -m 0700 -o 10001 -g 10001 /data /data/account /data/downloads
USER 10001:10001
ENV HOME=/data AXXT_HOME=/data/account AXXT_DOWNLOADS=/data/downloads
VOLUME ["/data"]
EXPOSE 6176
HEALTHCHECK --interval=20s --timeout=5s --retries=3 CMD ["/usr/local/bin/axxt", "health"]
ENTRYPOINT ["/usr/local/bin/axxt"]
CMD ["serve","--container","--listen","0.0.0.0:6176"]
