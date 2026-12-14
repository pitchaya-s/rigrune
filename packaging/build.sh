#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
case "$(uname -m)" in
    x86_64) ARCH=amd64 ;;
    aarch64) ARCH=arm64 ;;
    *) echo "Unsupported build architecture" >&2; exit 1 ;;
esac
VERSION=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)
export ARCH VERSION
command -v nfpm >/dev/null || { echo "Install nFPM to build packages" >&2; exit 1; }
mkdir -p target/packages
cargo build --release --locked
cp target/release/rigrune target/release/rigrune-cli
npm run build
cargo build --release --locked --features desktop
for format in deb rpm; do
    for variant in cli desktop; do
        nfpm package --config "packaging/$variant.yaml" --packager "$format" --target target/packages/
    done
done
