#!/bin/bash
# Builds the linux/amd64 release binary into ./dist/release, for when it has to be
# built here and copied to the server by hand.
#
#   scripts/build-release.sh
#
# The binary's name comes from `[[bin]]` in Cargo.toml, so renaming it needs no
# change here. Same toolchain image as the `Dockerfile` (change the `rust:` tag
# there and in `Dockerfile.build` together). On an Apple Silicon Mac the amd64
# compile runs under emulation and takes a while; the cargo caches make the next
# one quick.
#
# Optional environment:
#   PLATFORM=linux/arm64   build for another platform. It goes to ./dist/release-arm64, never
#                          ./dist/release, so a binary for the wrong machine can't be mistaken for the server's.
#   ALLOW_DIRTY=1          build with uncommitted changes (the recorded commit then won't match the binary)
set -euo pipefail

cd "$(dirname "$0")/.."
repo="$(git rev-parse --show-toplevel)"

if [ -z "${ALLOW_DIRTY:-}" ] && [ -n "$(git -C "$repo" status --porcelain --untracked-files=no)" ]; then
  echo "uncommitted changes: the binary would not match the commit it records (ALLOW_DIRTY=1 to build anyway)" >&2
  exit 1
fi

if ! docker info >/dev/null 2>&1; then
  echo "Docker is not running" >&2
  exit 1
fi

# The binary: the name of the first `[[bin]]` in Cargo.toml.
BIN_NAME="$(awk '/^\[\[bin\]\]/{b=1;next} b && /^name *=/{gsub(/.*= *"|".*/,"");print;exit}' Cargo.toml)"
if [ -z "$BIN_NAME" ]; then
  echo "could not read the [[bin]] name from Cargo.toml" >&2
  exit 1
fi

# One source of truth for the toolchain: the image the deploy `Dockerfile` builds with.
BUILDER_IMAGE="$(sed -n 's/^FROM \(rust:[^ ]*\) AS build.*/\1/p' Dockerfile | head -1)"
if [ -z "$BUILDER_IMAGE" ]; then
  echo "could not read the builder image from Dockerfile" >&2
  exit 1
fi

PLATFORM="${PLATFORM:-linux/amd64}"
case "$PLATFORM" in
  linux/amd64) out=./dist/release;       want="x86-64" ;;
  linux/arm64) out=./dist/release-arm64; want="aarch64" ;;
  *) echo "unsupported PLATFORM $PLATFORM (linux/amd64 or linux/arm64)" >&2; exit 1 ;;
esac

GIT_COMMIT="$(git rev-parse HEAD)"
echo "release build of ${BIN_NAME} $(git describe --tags --always) (${GIT_COMMIT}) for ${PLATFORM} with ${BUILDER_IMAGE}"

rm -rf "$out"
docker buildx build \
  --platform "${PLATFORM}" \
  --file Dockerfile.build \
  --target export \
  --output "type=local,dest=${out}" \
  --build-arg "BIN_NAME=${BIN_NAME}" \
  --build-arg "GIT_COMMIT=${GIT_COMMIT}" \
  --build-arg "BUILDER_IMAGE=${BUILDER_IMAGE}" \
  --build-arg "PLATFORM=${PLATFORM}" \
  --progress=plain \
  .

# Checks before the binary is shipped anywhere.
cd "$out"
test -s server
chmod +x server
shasum -a 256 -c server.sha256
mv server "$BIN_NAME"
sed -i.bak "s/  server\$/  ${BIN_NAME}/" server.sha256 && rm -f server.sha256.bak && mv server.sha256 "${BIN_NAME}.sha256"
test -x "$BIN_NAME"
shasum -a 256 -c "${BIN_NAME}.sha256"

# It must be for the machine it is going to: an arm64 binary on an amd64 server is "Exec format error".
if command -v file >/dev/null; then
  kind="$(file "$BIN_NAME")"
  echo "$kind" | grep -q "ELF 64-bit" || { echo "not a Linux binary: $kind" >&2; exit 1; }
  echo "$kind" | grep -q "$want" || { echo "wrong architecture for ${PLATFORM}: $kind" >&2; exit 1; }
fi
echo "built $(pwd)/${BIN_NAME} ($(wc -c < "$BIN_NAME" | tr -d ' ') bytes, ${PLATFORM}, commit $(cat COMMIT))"

# On the server: stop the service, keep the running binary as `${BIN_NAME}.previous`, put this one in its
# place, run `${BIN_NAME} migrate` (the server never migrates by itself), then start the service again.
#   scp ${out#./}/${BIN_NAME} <user>@<server>:<path>/${BIN_NAME}.new
