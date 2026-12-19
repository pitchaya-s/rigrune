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

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
for variant in cli desktop; do
    name=rigrune
    if [ "$variant" = cli ]; then name=rigrune-cli; fi
    binary=target/release/$name
    base=$name-$VERSION-linux-$(uname -m)
    # Record the glibc version required by this build host's toolchain.
    GLIBC=$(readelf --version-info "$binary" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1 | cut -d_ -f2)
    export GLIBC
    test -n "$GLIBC"
    for format in deb rpm; do
        nfpm package --config "packaging/$variant.yaml" --packager "$format" --target "$stage/$base.$format"
    done

    root=$stage/$base
    mkdir "$root"
    cp "$binary" "$root/rigrune"
    cp LICENSE THIRD_PARTY_NOTICES.md "$root/"
    if [ "$variant" = desktop ]; then
        cp --parents dist/licenses.md docs/assets/fonts/OFL.txt "$root/"
        cp packaging/rigrune.desktop icons/icon.png "$root/"
    fi
    tar -C "$stage" -czf "$stage/$base.tar.gz" "$base"
done
(cd "$stage" && sha256sum ./*.deb ./*.rpm ./*.tar.gz > SHA256SUMS)
cp "$stage"/*.deb "$stage"/*.rpm "$stage"/*.tar.gz "$stage"/SHA256SUMS target/packages/
