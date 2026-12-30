#!/bin/sh
# Makes fine.model and quick.model again from where they were published. Needs git, curl and uv, and about 10 GB.
set -e
here="$(cd "$(dirname "$0")" && pwd)"
work="${1:-$here/../target/models}"
mkdir -p "$work" && cd "$work"
[ -d lumen ] || git clone -q https://github.com/subhashhhhhh/lumen-cutout lumen
git -C lumen checkout -qf 26d6a010d30b9ce1c67af7dc3fa3ed92ee1edf24
git -C lumen apply "$here/lumen.patch"
uv run -q "$here/export.py" lumen fine.onnx
curl -sfL -o quick.onnx https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2netp.onnx
uv run -q "$here/pack.py" fine.onnx "$here/fine.model" --bits 8
uv run -q "$here/pack.py" quick.onnx "$here/quick.model" --bits 16
