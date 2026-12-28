#!/usr/bin/env bash
# Puts a revision of the renderer (falkonda/Falkonda-render) into this folder. Give it a clone of that repository and, if it is not
# to be the newest state there, a revision:
#   renderer/update.sh ../Falkonda-render [revision]
set -euo pipefail
from=$(cd "${1:?where is the clone of Falkonda-render}" && pwd)
cd "$(dirname "$0")"
rev=$(git -C "$from" rev-parse "${2:-HEAD}^{commit}")
crates="render-math render-kernel render-node-macro render-scene render-denoise render-session render-cuda render-studio"

rm -rf crates tools
# No tests and examples: they are run over there, and compare with files that stay there.
git -C "$from" archive "$rev" LICENSE NOTICE LICENCES-OTHERS.md Cargo.toml $(printf 'crates/%s ' $crates) |
    tar -x --exclude='*/tests' --exclude='*/tests.rs' --exclude='*/examples'
# The program for the graphics card lies there ready made. What it is made from and with comes along: the licence of the app wants
# that a copy has its whole source. It is not part of the workspace.
git -C "$from" archive "$rev" crates/render-cuda-kernel crates/render-cuda/examples/shorten.rs crates/render-cuda/tests/program.rs tools/cuda.sh | tar -x
# The networks that render-studio does not use are marked `extra` there.
for f in $(sed -nE 's/^ *[A-Za-z]+ "([a-z_]+)" extra,$/\1/p' crates/render-denoise/src/weights.rs); do rm "crates/render-denoise/weights/$f.tza"; done
# A workspace of only these crates.
awk -v keep="$crates" '
    BEGIN { n = split(keep, k, " ") }
    /^members = \[/ { print "members = ["; for (i = 1; i <= n; i++) print "  \"crates/" k[i] "\","; print "]"; skip = 1; next }
    skip { if (/^\]/) skip = 0; next }
    { print }' Cargo.toml > Cargo.toml.new
mv Cargo.toml.new Cargo.toml
# What only the tests that stay there need would keep cargo from reading this folder as a workspace, as tools/cuda.sh wants it.
sed -i -E '/^(oracle|render-dump)( |\.)/d' Cargo.toml crates/*/Cargo.toml
echo "$rev" > REVISION
echo "The renderer is at ${rev:0:7}."
