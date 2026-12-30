#!/bin/bash
# All tests, those of each file at the same time: most of them wait more than they work.
# With a command after it, that one runs at the same time too, and has to succeed as well.
set -euo pipefail

logs=$(mktemp -d)
declare -A running
start() {
    local name=$1
    shift
    "$@" >"$logs/$name" 2>&1 &
    running[$name]=$!
}

if (($#)); then
    start program "$@"
fi
if ! cargo test --locked --no-run; then
    # What still runs is of no use any more.
    kill "${running[@]}" 2>/dev/null || true
    exit 1
fi
start units cargo test --locked --lib --bins
start examples cargo test --locked --doc
for file in tests/*.rs; do
    name=$(basename "$file" .rs)
    start "$name" cargo test --locked --test "$name"
done

failed=0
for name in "${!running[@]}"; do
    wait "${running[$name]}" && state=passed || { state=FAILED && failed=1; }
    echo "::group::$name: $state"
    cat "$logs/$name"
    echo "::endgroup::"
done
exit $failed
