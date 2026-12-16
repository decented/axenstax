# Axe'n'Stax dedicated server — all-in-one image.
#
# Serves the game socket over TLS (wss /ws) and a static stub page from ONE origin,
# so a self-signed cert is trusted once and reused. A browser at the box's address
# sees only the stub, which says to join from the desktop app; the web build has no
# network join. The desktop app joins over plain ws://host:6767 (or wss).
#
# The engine binary is built ON THE HOST (see build.sh) and COPIED in, with the
# stub page — this image just packages them with Caddy. (Host build keeps the
# image small and avoids recompiling the whole Rust/wasm graph in Docker.)
#
# Layout the build expects under the build context (tools/dedicated-server/):
#   stage/axenstax-engine   — the release `--server` binary (glibc/linux-amd64)
#   stage/web/              — the static stub page (copied from ./web/ by build.sh)

# trixie (glibc 2.41), NOT bookworm (2.36): the engine binary is HOST-built, and a
# host/CI builder on Ubuntu 24.04 produces a binary that needs GLIBC_2.39. The runtime
# base must therefore be glibc >= the build host. bookworm is too old (the binary fails
# at load with `version GLIBC_2.39 not found`). Keep this >= the CI builder's glibc.
FROM debian:trixie-slim

# The engine links wgpu/winit/rodio/gilrs but `--server` never initialises them;
# only these libs are needed at LOAD time (ldd). Plus openssl for the cert and
# ca-certificates + curl to fetch the Caddy static binary. (trixie did the t64
# transition: libasound2 → libasound2t64.)
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      libasound2t64 libudev1 libcap2 openssl ca-certificates curl \
 && rm -rf /var/lib/apt/lists/*

# Caddy as a single static binary (no apt repo dance). Arch-aware: `TARGETARCH`
# is set automatically by `docker buildx` (amd64 / arm64) and defaults to amd64
# for a plain `docker build` on an x86 host — so the same Dockerfile builds an
# arm64 image on an arm64 NAS (or via buildx) and an amd64 image elsewhere.
#
# Checked against pinned SHA-512s before it is unpacked (2026-12 security review,
# D17): the values are upstream's caddy_<version>_checksums.txt, confirmed by hashing
# the downloads. Bumping CADDY_VERSION means updating both lines.
ARG CADDY_VERSION=2.8.4
ARG CADDY_SHA512_AMD64=b8bec15d14fb033562af9f207850027bcbaa1f891edc9efe00d38bf39e1bf9944f8b6b8eba041ddd4c171cd70c905174c704d705be2f23bc678fe1eaf37a2485
ARG CADDY_SHA512_ARM64=5466234be3e988071cef937aedbdd94c15b6f75cf7307397e67c2641219ac9bfe2c2bb3b31fc05bc68d3b6398bbe50abfa16ccf3b127318ccac31115ad26507c
ARG TARGETARCH=amd64
RUN case "$TARGETARCH" in \
      amd64) sum="$CADDY_SHA512_AMD64" ;; \
      arm64) sum="$CADDY_SHA512_ARM64" ;; \
      *) echo "no pinned Caddy checksum for $TARGETARCH" >&2; exit 1 ;; \
    esac \
 && curl -fsSL "https://github.com/caddyserver/caddy/releases/download/v${CADDY_VERSION}/caddy_${CADDY_VERSION}_linux_${TARGETARCH}.tar.gz" -o /tmp/caddy.tar.gz \
 && echo "${sum}  /tmp/caddy.tar.gz" | sha512sum -c - \
 && tar -xzf /tmp/caddy.tar.gz -C /usr/local/bin caddy \
 && rm -f /tmp/caddy.tar.gz \
 && chmod +x /usr/local/bin/caddy

COPY stage/axenstax-engine /usr/local/bin/axenstax-engine
COPY stage/web /srv/web
COPY Caddyfile /etc/caddy/Caddyfile
COPY Caddyfile.domain /etc/caddy/Caddyfile.domain
COPY entrypoint.sh /entrypoint.sh
RUN chmod +x /usr/local/bin/axenstax-engine /entrypoint.sh

# World saves live on a volume so they survive container recreation.
# AXENSTAX_DATA_DIR = the same volume: native state (profile/, settings) lives
# there in place and the engine never migrates/copies anything (data_dir.rs).
ENV AXENSTAX_WORLDS_DIR=/worlds \
    AXENSTAX_DATA_DIR=/worlds \
    AXENSTAX_WORLD=server-world \
    AXENSTAX_GAMEMODE=survival \
    AXENSTAX_MAX_PLAYERS=8 \
    AXENSTAX_WS_PORT=6767 \
    AXENSTAX_SERVER_NAME="Axe'n'Stax Server" \
    AXENSTAX_AUTOSAVE_SECS=60
VOLUME ["/worlds"]

# 8443 = the stub page (HTTPS) + game socket (WSS /ws) (self-signed / no-domain).
# 6767 = game socket (plain ws) for native clients ("STAX"/"6-7" — see ws_transport.rs).
# 80/443 = ACME HTTP-01 challenge + public HTTPS when AXENSTAX_DOMAIN is set (VPS).
EXPOSE 80 443 8443 6767

ENTRYPOINT ["/entrypoint.sh"]
