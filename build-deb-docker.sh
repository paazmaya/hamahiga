#!/usr/bin/env sh
# Build the Debian 13 package using a pinned native environment.

set -eu

RUST_IMAGE="docker.io/library/rust:1.92.0-trixie@sha256:f58923369ba295ae1f60bc49d03f2c955a5c93a0b7d49acfb2b2a65bebaf350d"

PROJECT_DIR="$(cd "$(dirname "$0")" && pwd)"
OUTPUT_DIR="${PROJECT_DIR}/target/debian"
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

mkdir -p "${OUTPUT_DIR}"
echo "=== Building hamahiga Debian package using ${RUST_IMAGE} ==="

docker run --rm \
    --user root \
    --entrypoint /bin/sh \
    -e HOST_UID="${HOST_UID}" \
    -e HOST_GID="${HOST_GID}" \
    --mount "type=bind,src=${PROJECT_DIR},dst=/work,readonly" \
    --mount "type=bind,src=${OUTPUT_DIR},dst=/output" \
    -w /work \
    "${RUST_IMAGE}" -euc '
        echo "--> Installing Debian 13 development and packaging dependencies..."
        apt-get update
        DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
            clang dpkg-dev libavcodec-dev libavformat-dev libavutil-dev libclang-dev pkg-config
        dpkg-query -W -f="\${binary:Package}=\${Version}\n" | sort > /output/native-packages.lock

        echo "--> Configuring Linux build environment..."
        unset FFMPEG_DIR || true
        unset LIBCLANG_PATH || true
        export PKG_CONFIG_PATH=""
        export LDFLAGS=""
        export CPPFLAGS=""
        export HAMAHIGA_DISABLE_GPAC=1
        export CARGO_TARGET_DIR="/tmp/hamahiga-target"

        rustc --version
        cargo --version
        pkg-config --modversion libavformat libavcodec libavutil

        echo "--> Building release binary with locked dependencies..."
        cargo build --release --locked
        cargo test --release --locked

        PKG_NAME="$(sed -n '\''s/^name = "\(.*\)"/\1/p'\'' Cargo.toml | head -n 1)"
        PKG_VERSION="$(sed -n '\''s/^version = "\(.*\)"/\1/p'\'' Cargo.toml | head -n 1)"
        PKG_DESC="$(sed -n '\''s/^description = "\(.*\)"/\1/p'\'' Cargo.toml | head -n 1)"
        PKG_HOMEPAGE="$(sed -n '\''s/^repository = "\(.*\)"/\1/p'\'' Cargo.toml | head -n 1)"
        PKG_MAINTAINER="$(sed -n '\''s/^maintainer = "\(.*\)"/\1/p'\'' Cargo.toml | head -n 1)"
        DEB_ARCH="$(dpkg --print-architecture)"

        PACKAGE_WORK="$(mktemp -d "/tmp/hamahiga-deb.XXXXXX")"
        trap '\''rm -rf "${PACKAGE_WORK}"'\'' EXIT
        STAGE_DIR="${PACKAGE_WORK}/debian/${PKG_NAME}"
        mkdir -p \
            "${STAGE_DIR}/DEBIAN" \
            "${STAGE_DIR}/usr/bin" \
            "${STAGE_DIR}/usr/share/doc/${PKG_NAME}"

        install -m 0755 "${CARGO_TARGET_DIR}/release/${PKG_NAME}" "${STAGE_DIR}/usr/bin/${PKG_NAME}"
        install -m 0644 README.md "${STAGE_DIR}/usr/share/doc/${PKG_NAME}/README.md"
        install -m 0644 LICENSE "${STAGE_DIR}/usr/share/doc/${PKG_NAME}/copyright"

        printf "Source: %s\n\nPackage: %s\nArchitecture: any\n" "${PKG_NAME}" "${PKG_NAME}" \
            > "${PACKAGE_WORK}/debian/control"
        SHLIB_DEPS="$(cd "${PACKAGE_WORK}" && dpkg-shlibdeps -O -e"debian/${PKG_NAME}/usr/bin/${PKG_NAME}")"
        DEPENDS="${SHLIB_DEPS#shlibs:Depends=}"
        if [ -z "${DEPENDS}" ] || [ "${DEPENDS}" = "${SHLIB_DEPS}" ]; then
            echo "Error: could not derive runtime dependencies for ${PKG_NAME}." >&2
            exit 1
        fi
        INSTALLED_SIZE="$(du -sk "${STAGE_DIR}/usr" | cut -f1)"
        cat > "${STAGE_DIR}/DEBIAN/control" <<EOF
Package: ${PKG_NAME}
Version: ${PKG_VERSION}
Section: video
Priority: optional
Architecture: ${DEB_ARCH}
Installed-Size: ${INSTALLED_SIZE}
Depends: ${DEPENDS}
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
        dpkg-deb --contents "${DEB_FILE}" > "${CONTENTS_FILE}"
        cat "${CONTENTS_FILE}"
        (cd /output && sha256sum "$(basename "${DEB_FILE}")") > "${HASH_FILE}"
        chown \
            "${HOST_UID}:${HOST_GID}" \
            "${DEB_FILE}" \
            "${CONTENTS_FILE}" \
            "${HASH_FILE}" \
            /output/native-packages.lock
    '

echo "=== Done! Package and verification files written to ${OUTPUT_DIR} ==="
