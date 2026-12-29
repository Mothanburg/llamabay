#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
target=$(python3 scripts/targets.py native "${TARGET:-}")
case "$target" in
  x86_64-unknown-linux-gnu) arch=amd64 ;;
  aarch64-unknown-linux-gnu) arch=arm64 ;;
  *) echo "Unsupported Linux host: $target" >&2; exit 1 ;;
esac
image="llamabay-build:20.04-$arch"
out="$PWD/target/focal/$target"
registry="${CARGO_HOME:-$HOME/.cargo}/registry"
common=(--rm --network none --cap-drop ALL --security-opt no-new-privileges
        --user "$(id -u):$(id -g)" -e TARGET="$target" -e ARCH="$arch"
        -v "$PWD/scripts:/src/scripts:ro" -v "$PWD/packaging:/src/packaging:ro"
        -v "$PWD/Cargo.toml:/src/Cargo.toml:ro")

check_image() {
  [[ $(docker image inspect --format '{{.Architecture}}' "$image") == "$arch" ]] ||
    { echo "Expected $arch Docker image" >&2; exit 1; }
}

case "${1:-build}" in
  build)
    cargo fetch --locked --target "$target"
    docker build -t "$image" packaging/linux
    check_image
    mkdir -p "$out"
    docker run "${common[@]}" --tmpfs /cargo:mode=1777 \
      -v "$(rustc --print sysroot):/opt/rust:ro" \
      -v "$registry/cache:/cache:ro" -v "$registry/index:/index:ro" \
      -v "$PWD/crates:/src/crates:ro" -v "$PWD/locales:/src/locales:ro" \
      -v "$PWD/Cargo.lock:/src/Cargo.lock:ro" \
      -v "$out:/src/target" "$image" bash -euc '
        test "$(dpkg --print-architecture)" = "$ARCH"
        test "$(getconf GNU_LIBC_VERSION)" = "glibc 2.31"
        python3 scripts/targets.py native "$TARGET"
        mkdir -p /cargo/registry
        ln -s /cache /index /cargo/registry/
        cargo build --offline --release --locked -p llamabay
        target/release/llamabay --version
      '
    ;;
  test)
    check_image
    archive=$(realpath -e "$2")
    docker run "${common[@]}" -v "$archive:/src/$(basename "$archive"):ro" \
      -v "$PWD/LICENSE-MIT:/src/LICENSE-MIT:ro" -v "$PWD/LICENSE-APACHE:/src/LICENSE-APACHE:ro" \
      -v "$PWD/THIRD_PARTY_LICENSES.md:/src/THIRD_PARTY_LICENSES.md:ro" \
      "$image" python3 scripts/check_package.py "$(basename "$archive")" "$3" "$target"
    ;;
  *) echo "Usage: $0 build | test archive.tar.gz version" >&2; exit 2 ;;
esac
