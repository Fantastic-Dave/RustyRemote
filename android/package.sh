#!/bin/bash
# Wraps the built libraries as APKs: one for each kind of phone, and one that holds them all.
# Needs ANDROID_HOME with build-tools and a platform. Libraries come from target/<triple>/release.
# Signs with KEYSTORE and KEYPASS when they're set; without them the APKs stay unsigned.
set -euo pipefail
cd "$(dirname "$0")/.."
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1); IFS=. read -r A B C <<<"$V"; CODE=$((A * 10000 + B * 100 + C)); MIN=26
BT=$(ls -d "$ANDROID_HOME"/build-tools/3[5-9]* | sort -V | tail -1); JAR=$(ls "$ANDROID_HOME"/platforms/android-3[5-9]/android.jar | sort -V | tail -1); PATH="$BT:$PATH"
W=target/apk; O=target/dist; rm -rf $W; mkdir -p $W/cls $O
aapt2 compile --dir android/res -o $W/res.zip
aapt2 link -o $W/base.apk -I "$JAR" --manifest android/AndroidManifest.xml --java $W/gen --min-sdk-version $MIN --target-sdk-version 35 --version-code $CODE --version-name "$V" $W/res.zip
javac -nowarn --release 11 -cp "$JAR" -d $W/cls $(find android/java $W/gen -name '*.java')
d8 --release --min-api $MIN --lib "$JAR" --output $W $(find $W/cls -name '*.class')
make() { # name, then pairs of abi and triple
  local n=$1; shift; rm -rf $W/x; mkdir -p $W/x; cp $W/base.apk $W/x/a.apk; cp $W/classes.dex $W/x/
  while [ $# -gt 0 ]; do mkdir -p $W/x/lib/$1; cp target/$2/release/librustyremote.so $W/x/lib/$1/; shift 2; done
  (cd $W/x && zip -q9 a.apk classes.dex $(find lib -name '*.so')); local out=$O/RustyRemote-$V-android-$n.apk; rm -f "$out"; zipalign -f 4 $W/x/a.apk "$out"
  if [ -n "${KEYSTORE:-}" ]; then apksigner sign --ks "$KEYSTORE" --ks-pass "pass:$KEYPASS" --min-sdk-version $MIN "$out"; rm -f "$out.idsig"; fi; ls -la "$out"
}
make arm64-v8a arm64-v8a aarch64-linux-android
make armeabi-v7a armeabi-v7a armv7-linux-androideabi
make x86_64 x86_64 x86_64-linux-android
make universal arm64-v8a aarch64-linux-android armeabi-v7a armv7-linux-androideabi x86_64 x86_64-linux-android
