#!/bin/sh
# bench/encoders/run.sh <folder of photos>, inside the build container. Results go to out/.
set -e
cd "$(dirname "$0")/../.."
mkdir -p out
if [ ! -d target/jpegli ]; then
  git clone -q --depth 1 --recurse-submodules --shallow-submodules https://github.com/google/jpegli target/jpegli
fi
git -C target/jpegli rev-parse HEAD > out/jpegli-commit.txt
cmake -S target/jpegli -B target/jpegli/build -G Ninja -DCMAKE_BUILD_TYPE=Release -DBUILD_TESTING=OFF \
  -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ > /dev/null
ninja -C target/jpegli/build cjpegli > /dev/null
cargo run --release --manifest-path bench/encoders/Cargo.toml --target-dir target/bench -- \
  "$1" target/jpegli/build/tools/cjpegli > out/encoders.tsv
