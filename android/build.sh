#!/bin/bash
# Builds the library for the processors of phones, then the app, in `app/build/outputs/apk`. Needs the Android SDK in
# `ANDROID_HOME`, its NDK, and Gradle 8.14.
#   ./build.sh debug        only for this processor type: ABIS=x86_64 ./build.sh debug
#   ./build.sh release      not signed: `sign.sh` does it
set -euo pipefail
cd "$(dirname "$0")"
kind=${1:-debug}
ndk=${ANDROID_NDK_HOME:-$(ls -d "$ANDROID_HOME"/ndk/* | sort -V | tail -1)}
tools=$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin
api=30
for abi in ${ABIS:-arm64-v8a armeabi-v7a x86_64}; do
  case $abi in
    arm64-v8a) target=aarch64-linux-android; clang=$target$api-clang ;;
    armeabi-v7a) target=armv7-linux-androideabi; clang=armv7a-linux-androideabi$api-clang ;;
    x86_64) target=x86_64-linux-android; clang=$target$api-clang ;;
    *) echo "Unknown processor: $abi" >&2; exit 1 ;;
  esac
  name=${target//-/_}
  export "CC_$name=$tools/$clang" "AR_$name=$tools/llvm-ar"
  upper=${name^^}
  export "CARGO_TARGET_${upper}_LINKER=$tools/$clang"
  # Newer phones have memory pages of 16 KB.
  export "CARGO_TARGET_${upper}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384"
  cargo build --locked --release --target "$target"
  install -Dm 644 "${CARGO_TARGET_DIR:-target}/$target/release/liblys.so" "app/src/main/jniLibs/$abi/liblys.so"
done
# What Lys is made of goes with it.
{
  python3 ../linux/licenses.py
  printf '%s\nAndroidX and Kotlin - Apache-2.0\n' "$(printf '=%.0s' {1..80})"
  printf '%s\nFluent System Icons\n' "$(printf '=%.0s' {1..80})"
  cat ../linux/assets/icons.LICENSE
} > app/src/main/assets/LICENSES.txt
gradle --console=plain "assemble${kind^}"
