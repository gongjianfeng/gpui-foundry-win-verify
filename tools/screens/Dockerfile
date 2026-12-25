# Screenshot container for `tools/screens.sh`.
#
# Ubuntu 24.04 matches CI and supplies the GPUI Linux build dependencies, Mesa
# lavapipe (software Vulkan, used by `current_headless_renderer()`), and a
# pinned font set so text renders the same on every machine. There is no Xvfb
# or display server: offscreen rendering draws straight to a texture.
#
# The image is built with native architecture only (never `--platform`). Rust
# and cargo-nextest come from the project's mise.toml `[tools]` table, which
# tools/screens.sh copies into the build context as `mise.toml`.
FROM ubuntu:24.04

ARG DEBIAN_FRONTEND=noninteractive
RUN apt-get update -qq && apt-get install -y -qq --no-install-recommends \
    ca-certificates curl git xz-utils \
    build-essential pkg-config cmake clang \
    libfontconfig-dev libxkbcommon-x11-dev libxcb1-dev libx11-xcb-dev \
    libwayland-dev libvulkan-dev libvulkan1 vulkan-validationlayers \
    libssl-dev libzstd-dev libasound2-dev libwebkit2gtk-4.1-dev \
    mesa-vulkan-drivers \
    fonts-dejavu-core fonts-noto-cjk \
    && rm -rf /var/lib/apt/lists/*

# Keep mise, apt and the toolchain layers cached: the build context only holds
# mise.toml's `[tools]` table, so source edits never rebuild them.
RUN curl -fsSL https://mise.run | sh
ENV PATH="/root/.local/bin:/root/.local/share/mise/shims:${PATH}"
COPY mise.toml /tmp/mise/mise.toml
RUN cd /tmp/mise && mise trust -q && mise install -q

WORKDIR /src
