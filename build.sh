#!/bin/bash
# build.sh: the new binary, from $REPO (this repository) with the patched fork in $SCRATCH/format/oxc
cd "${REPO:?}" || exit 1
date +%T
CARGO_BUILD_JOBS=${JOBS:-2} cargo build --release -p rsvelte_command_line --bin rsvelte "$@" \
  --config "paths=[\"${SCRATCH:?}/format/oxc\"]"
echo "exit $?"; date +%T
