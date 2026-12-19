#!/usr/bin/env bash
# Runs a command in the jail of the hostile-repository suite. It runs on Linux, with Docker.
#
#   bash scripts/jail.sh --pull
#   JAIL_SECONDS=<n> bash scripts/jail.sh <project> <fam> <command...>
#
# The first form downloads the jail's image. The second runs <command...> in a
# container with no network, with <fam> on its path as `fam` and <project> as
# its current folder and the one place on a disk it can write, for at most
# JAIL_SECONDS seconds. It exits with the command's code: 124 when the command
# ran past the bound, and 137 when it was killed 2 seconds after that or at the
# memory limit. It fails when JAIL_SECONDS isn't set or is 0, which `timeout`
# reads as no bound, and exits 125 when Docker can't start the container.
# Never mount more, drop a flag or add a capability to make a test pass.
set -euo pipefail

# The system the `attacks` job runs on, so the `fam` built there runs here. The
# two change together.
IMAGE=ubuntu:24.04@sha256:b70dd3c4c01054b2d52f59986b17a9b070612a0a8eee1bc8a8dde885bd120e18

if [ "${1-}" = --pull ]; then
    docker pull --quiet "$IMAGE" >/dev/null
    exit
fi

project=$1
fam=$2
shift 2
: "${JAIL_SECONDS:?set it to the time bound in seconds}"
[ "$JAIL_SECONDS" -gt 0 ] || { echo "scripts/jail.sh: JAIL_SECONDS must be over 0" >&2; exit 1; }
exec docker run --rm --pull never --network none --ipc none --read-only --cap-drop ALL \
    --security-opt no-new-privileges --pids-limit 64 --memory 1g --memory-swap 1g \
    --user "$(id -u):$(id -g)" -v "$project:/project" -v "$fam:/usr/local/bin/fam:ro" \
    -w /project "$IMAGE" timeout -k 2 "$JAIL_SECONDS" "$@"
