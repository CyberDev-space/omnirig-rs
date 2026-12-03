#!/bin/sh
# Puts the OmniRig source that this port follows into reference/OmniRig, at the pinned commit.
# reference/ is not committed (see PROVENANCE.md).
set -eu

URL=https://github.com/VE3NEA/OmniRig.git
COMMIT=e2f5d9ba7f0d7a3563e49fa2f3de417bfc8c749f
DIR=reference/OmniRig

cd "$(dirname "$0")/.."

if [ ! -d "$DIR/.git" ]; then
    git clone --quiet "$URL" "$DIR"
fi
git -C "$DIR" fetch --quiet origin
git -C "$DIR" -c advice.detachedHead=false checkout --quiet "$COMMIT"

if [ "$(git -C "$DIR" rev-parse HEAD)" != "$COMMIT" ]; then
    echo "reference/OmniRig is not at $COMMIT" >&2
    exit 1
fi
echo "reference/OmniRig at $COMMIT"
