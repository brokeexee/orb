#!/usr/bin/env sh
# Rewrites the files in data/ from the model. Review the diff before committing:
# a change here means the published reference figures have moved.
set -eu
cd "$(dirname "$0")/.."

cargo run --quiet --package orb-cli -- export > data/reference-cluster.csv
for contract in scenarios/*.contract; do
    name=$(basename "$contract" .contract)
    [ "$name" = reference ] && continue
    cargo run --quiet --package orb-cli -- export --contract "$contract" 1 2 3 4 5 6 7 8 9 10 11 12 \
        > "data/cluster-$name.csv"
done
ls -l data
