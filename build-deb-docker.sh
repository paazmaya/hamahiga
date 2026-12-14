#!/usr/bin/env sh
# ============================================================================
# build-deb-docker.sh - Build Debian (.deb) package inside Docker
# Uses Chainguard Wolfi-based Rust image: cgr.dev/chainguard/rust:latest-dev
# Reference: https://images.chainguard.dev/directory/image/rust/overview
# ============================================================================

set -eu

IMAGE="${CHAINGUARD_RUST_IMAGE:-cgr.dev/chainguard/rust:latest-dev}"
PROJECT_DIR="$(cd "$(dirname "$0")" && pwd)"
HOST_UID="$(id -u)"
HOST_GID="$(id -g)"

if ! command -v docker >/dev/null 2>&1; then
    echo "Error: docker CLI is not installed or not in PATH." >&2
    exit 1
fi

if ! docker info >/dev/null 2>&1; then
    echo "Error: Docker daemon is not running. Start Docker Desktop and try again." >&2
    exit 1
fi

echo "=== Building hamahiga Debian package using ${IMAGE} ==="

# Note: cgr.dev/chainguard/rust:latest-dev defaults to USER 65532 (nonroot)
# and ENTRYPOINT ["/usr/bin/rustc"], so we override both to install Wolfi
# dependencies via apk and run the build script.
docker run --rm \
    --user root \
    --entrypoint /bin/sh \
    -e HOST_UID="${HOST_UID}" \
    -e HOST_GID="${HOST_GID}" \
    -v "${PROJECT_DIR}:/work" \
    -w /work \
    "${IMAGE}" -euc '
        echo "--> Installing build and packaging dependencies via apk..."
        apk update
        apk add --no-cache \
            build-base \
            clang \
            ffmpeg-dev \
            pkgconf \
            dpkg \
            xz

        if apk info -e gpac-dev >/dev/null 2>&1 || apk search -q gpac-dev | grep -q "^gpac-dev$"; then
            apk add --no-cache gpac-dev
        fi

        echo "--> Configuring Linux build environment..."
        unset FFMPEG_DIR || true
        unset LIBCLANG_PATH || true
        export PKG_CONFIG_PATH="/usr/lib/pkgconfig:/usr/share/pkgconfig"
        export LDFLAGS="-L/usr/lib"
        export CPPFLAGS="-I/usr/include"
        export CARGO_TARGET_DIR="/tmp/hamahiga-target"

        rustc --version
        cargo --version
        pkg-config --modversion libavformat libavcodec libavutil libswscale

        echo "--> Building release binary with preferred static native libraries..."
        cargo build --release --features static-native

        echo "--> Running unit tests..."
        cargo test --release

        PKG_NAME="$(sed -n '\''s/^name = "\(.*\)"/\1/p'\'' Cargo.toml | head -n 1)"
        PKG_VERSION="$(sed -n '\''s/^version = "\(.*\)"/\1/p'\'' Cargo.toml | head -n 1)"
        PKG_DESC="$(sed -n '\''s/^description = "\(.*\)"/\1/p'\'' Cargo.toml | head -n 1)"
        PKG_HOMEPAGE="$(sed -n '\''s/^homepage = "\(.*\)"/\1/p'\'' Cargo.toml | head -n 1)"
        PKG_MAINTAINER="$(sed -n '\''s/^maintainer = "\(.*\)"/\1/p'\'' Cargo.toml | head -n 1)"
        DEB_ARCH="$(dpkg --print-architecture)"

        STAGE_DIR="/tmp/deb-stage/${PKG_NAME}_${PKG_VERSION}_${DEB_ARCH}"
        rm -rf "${STAGE_DIR}"
        mkdir -p \
            "${STAGE_DIR}/DEBIAN" \
            "${STAGE_DIR}/usr/bin" \
            "${STAGE_DIR}/usr/share/doc/${PKG_NAME}"

        install -m 0755 "${CARGO_TARGET_DIR}/release/${PKG_NAME}" "${STAGE_DIR}/usr/bin/${PKG_NAME}"
        install -m 0644 README.md "${STAGE_DIR}/usr/share/doc/${PKG_NAME}/README.md"
        install -m 0644 LICENSE "${STAGE_DIR}/usr/share/doc/${PKG_NAME}/copyright"

        INSTALLED_SIZE="$(du -sk "${STAGE_DIR}/usr" | cut -f1)"

        cat > "${STAGE_DIR}/DEBIAN/control" <<EOF
Package: ${PKG_NAME}
Version: ${PKG_VERSION}
Section: video
Priority: optional
Architecture: ${DEB_ARCH}
Installed-Size: ${INSTALLED_SIZE}
Depends: libc6
Maintainer: ${PKG_MAINTAINER}
Homepage: ${PKG_HOMEPAGE}
Description: ${PKG_DESC}
EOF
        chmod 0755 "${STAGE_DIR}/DEBIAN"
        chmod 0644 "${STAGE_DIR}/DEBIAN/control"

        OUT_DIR="/work/target/debian"
        mkdir -p "${OUT_DIR}"
        DEB_FILE="${OUT_DIR}/${PKG_NAME}_${PKG_VERSION}_${DEB_ARCH}.deb"

        echo "--> Packaging ${DEB_FILE}..."
        dpkg-deb --root-owner-group -Zxz --build "${STAGE_DIR}" "${DEB_FILE}"

        chown -R "${HOST_UID}:${HOST_GID}" "${OUT_DIR}"

        echo "--> Verifying Debian package..."
        dpkg-deb --info "${DEB_FILE}"
        dpkg-deb --contents "${DEB_FILE}"
    '

echo "=== Done! Package written to target/debian/ ==="
