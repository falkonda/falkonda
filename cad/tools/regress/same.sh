#!/usr/bin/env bash
# same.sh OLD NEW: runs every stored script with two builds of `kern` and compares what they print
# and write. Files may differ in the order of faces only; look at them before trusting a change.
A=$(realpath "$1") && B=$(realpath "$2") || exit 2
W=$(mktemp -d); export A B W; cd "$(dirname "$0")/scripts" || exit 1
one() {
  n=$(echo "$1" | tr '/' '_'); mkdir -p "$W/$n/a" "$W/$n/b"
  for v in a b; do [ $v = a ] && k=$A || k=$B; timeout 60 "$k" run "$1" --out "$W/$n/$v" > "$W/$n/$v.txt" 2>&1 < /dev/null; echo "exit $?" >> "$W/$n/$v.txt"; done
  cmp -s "$W/$n/a.txt" "$W/$n/b.txt" || { echo "TEXT $1"; diff "$W/$n/a.txt" "$W/$n/b.txt" | head -6; }
  for s in "$W/$n/a"/*; do [ -f "$s" ] && ! cmp -s "$s" "$W/$n/b/$(basename "$s")" && echo "FILE $1 $(basename "$s")"; done
}
export -f one
find . -name '*.kern' | sort | xargs -P 4 -I{} bash -c 'one "{}"' > "$W/report.txt"
echo "$(find . -name '*.kern' | wc -l) scripts, text differs: $(grep -c ^TEXT "$W/report.txt"), files differ: $(grep -c ^FILE "$W/report.txt"), report: $W/report.txt"
