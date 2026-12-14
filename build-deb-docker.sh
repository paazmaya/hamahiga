#!/usr/bin/env sh
# Build the Debian package using an immutable, caller-selected container image.

set -eu

CHAINGUARD_RUST_IMAGE="cgr.dev/chainguard/rust@sha256:536da85dabee2d92a833cf775a0e1caa165b7044d8b719d0a7d354d8f6adcd90"

PROJECT_DIR="$(cd "$(dirname "$0")" && pwd)"
OUTPUT_DIR="${PROJECT_DIR}/target/debian"
HOST_UID="$(id -u)"
HOST_GID="$(id -g)"
APK_BUILD_DEPS="$(tr '\n' ' ' < "${PROJECT_DIR}/.wolfi-packages.lock")"

if ! command -v docker >/dev/null 2>&1; then
    echo "Error: docker CLI is not installed or not in PATH." >&2
    exit 1
fi

if ! docker info >/dev/null 2>&1; then
    echo "Error: Docker daemon is not running. Start Docker Desktop and try again." >&2
    exit 1
fi

mkdir -p "${OUTPUT_DIR}"
echo "=== Building hamahiga Debian package using ${CHAINGUARD_RUST_IMAGE} ==="

docker run --rm \
    --user root \
    --entrypoint /bin/sh \
    -e HOST_UID="${HOST_UID}" \
    -e HOST_GID="${HOST_GID}" \
    -e APK_BUILD_DEPS="${APK_BUILD_DEPS}" \
    --mount "type=bind,src=${PROJECT_DIR},dst=/work,readonly" \
    --mount "type=bind,src=${OUTPUT_DIR},dst=/output" \
    -w /work \
    "${CHAINGUARD_RUST_IMAGE}" -euc '
        echo "--> Installing the locked native dependency graph via apk..."
        # Intentional word splitting: this value comes from the checked-in lockfile.
        set -- ${APK_BUILD_DEPS}
        apk add --no-cache "$@"
        for package in "$@"; do
            installed="${package%=*}-${package#*=}"
            if ! apk info -v | grep -Fx "${installed}" >/dev/null; then
                echo "Installed package does not match lock entry: ${package}" >&2
                exit 1
            fi
        done
        apk info -v | sort > /output/native-packages.lock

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

        echo "--> Building release binary with locked dependencies..."
        cargo build --release --locked --features static-native
        cargo test --release --locked

        PKG_NAME="$(sed -n '\''s/^name = "\(.*\)"/\1/p'\'' Cargo.toml | head -n 1)"
        PKG_VERSION="$(sed -n '\''s/^version = "\(.*\)"/\1/p'\'' Cargo.toml | head -n 1)"
        PKG_DESC="$(sed -n '\''s/^description = "\(.*\)"/\1/p'\'' Cargo.toml | head -n 1)"
        PKG_HOMEPAGE="$(sed -n '\''s/^homepage = "\(.*\)"/\1/p'\'' Cargo.toml | head -n 1)"
        PKG_MAINTAINER="$(sed -n '\''s/^maintainer = "\(.*\)"/\1/p'\'' Cargo.toml | head -n 1)"
        DEB_ARCH="$(dpkg --print-architecture)"

        STAGE_DIR="$(mktemp -d "/tmp/hamahiga-deb.XXXXXX")"
        trap '\''rm -rf "${STAGE_DIR}"'\'' EXIT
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

        DEB_FILE="/output/${PKG_NAME}_${PKG_VERSION}_${DEB_ARCH}.deb"
        CONTENTS_FILE="${DEB_FILE}.contents.txt"
        HASH_FILE="${DEB_FILE}.sha256"
        dpkg-deb --root-owner-group -Zxz --build "${STAGE_DIR}" "${DEB_FILE}"
        dpkg-deb --info "${DEB_FILE}"
        dpkg-deb --contents "${DEB_FILE}" | tee "${CONTENTS_FILE}"
        sha256sum "${DEB_FILE}" > "${HASH_FILE}"
        chown \
            "${HOST_UID}:${HOST_GID}" \
            "${DEB_FILE}" \
            "${CONTENTS_FILE}" \
            "${HASH_FILE}" \
            /output/native-packages.lock
    '

echo "=== Done! Package and verification files written to ${OUTPUT_DIR} ==="
