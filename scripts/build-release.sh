#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
COMPILER_DIR="${REPO_ROOT}/compiler"
BIN_PATH="${COMPILER_DIR}/target/release/sting"

echo "Building sting (release)..."
(cd "${COMPILER_DIR}" && cargo build --release)

if [[ ! -f "${BIN_PATH}" ]]; then
    echo "error: expected binary not found at ${BIN_PATH}" >&2
    exit 1
fi

SIZE_BYTES="$(wc -c < "${BIN_PATH}" | tr -d '[:space:]')"
SIZE_MIB="$(awk -v b="${SIZE_BYTES}" 'BEGIN { printf "%.2f", b / (1024 * 1024) }')"

echo "Binary: ${BIN_PATH}"
echo "Size:   ${SIZE_BYTES} bytes (${SIZE_MIB} MiB)"

if VERSION_OUT="$("${BIN_PATH}" --version 2>&1)"; then
    echo "Version: ${VERSION_OUT}"
else
    echo "Version: (--version not yet supported by this build)"
fi
