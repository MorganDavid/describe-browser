#!/bin/sh
# Opens a browser with a checklist of features to try by hand. Ctrl-C quits.
# Usage: ./open-test-config.sh [--release]
set -eu
cd "$(dirname "$0")"
exec ./run.sh "$@" --config test-config
