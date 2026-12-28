#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
image=llamabay-build:20.04
out="$PWD/target/focal"
registry="${CARGO_HOME:-$HOME/.cargo}/registry"
case "${1:-build}" in
  build)
    cargo fetch --locked --target x86_64-unknown-linux-gnu
    docker build -t "$image" packaging/linux
    mkdir -p "$out"
    # Expose only source files, the compiler and the public dependency cache.
    docker run --rm --network none --cap-drop ALL --security-opt no-new-privileges \
      --user "$(id -u):$(id -g)" --tmpfs /cargo:mode=1777 \
      -v "$(rustc --print sysroot):/opt/rust:ro" \
      -v "$registry/cache:/cache:ro" -v "$registry/index:/index:ro" \
      -v "$PWD/crates:/src/crates:ro" -v "$PWD/locales:/src/locales:ro" \
      -v "$PWD/Cargo.toml:/src/Cargo.toml:ro" -v "$PWD/Cargo.lock:/src/Cargo.lock:ro" \
      -v "$out:/src/target" "$image" bash -euc '
        mkdir -p /cargo/registry
        ln -s /cache /index /cargo/registry/
        getconf GNU_LIBC_VERSION
        cargo build --offline --release --locked -p llamabay
        target/release/llamabay --version
      '
    ;;
  test)
    docker run --rm --network none --cap-drop ALL --security-opt no-new-privileges \
      --user "$(id -u):$(id -g)" -v "$PWD/dist:/src/dist:ro" \
      -v "$PWD/scripts:/src/scripts:ro" "$image" python3 scripts/check_package.py "$2" "$3"
    ;;
  *) echo "Usage: $0 build | test dist/archive.tar.gz version" >&2; exit 2 ;;
esac
