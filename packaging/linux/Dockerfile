# Build against the oldest supported glibc. Rust and crate sources come from the host.
FROM ubuntu:20.04
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    build-essential ca-certificates clang cmake pkg-config python3 \
    libfontconfig-dev libfreetype-dev libwayland-dev libxkbcommon-dev \
    libxkbcommon-x11-dev libx11-xcb-dev libvulkan-dev mesa-vulkan-drivers \
    libssl-dev libzstd-dev && rm -rf /var/lib/apt/lists/*
ENV PATH=/opt/rust/bin:$PATH CARGO_HOME=/cargo HOME=/tmp
WORKDIR /src
