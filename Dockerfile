# markblog 多阶段镜像：dev（测试/CI）→ builder（release）→ runtime（仅二进制）
ARG RUST_IMAGE=rust:1.85-bookworm

FROM ${RUST_IMAGE} AS dev
RUN apt-get update \
    && apt-get install -y --no-install-recommends python3 ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 1000 markblog \
    && useradd --uid 1000 --gid 1000 --create-home markblog \
    && mkdir -p /cargo/registry /cargo/git /workspace/target \
    && chown -R markblog:markblog /cargo /workspace
WORKDIR /workspace
ENV CARGO_HOME=/cargo CARGO_TARGET_DIR=/workspace/target
USER markblog

FROM dev AS builder
COPY --chown=markblog:markblog . .
RUN cargo build --release --locked

FROM debian:bookworm-slim AS runtime
RUN groupadd --gid 1000 markblog \
    && useradd --uid 1000 --gid 1000 --create-home markblog
COPY --from=builder /workspace/target/release/markblog /usr/local/bin/markblog
USER markblog
WORKDIR /workspace
EXPOSE 8080
ENTRYPOINT ["markblog"]
