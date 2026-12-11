#!/bin/bash
# Construit l'APK (arm64 + x86_64) sans Gradle : cargo-ndk, aapt2, zipalign, apksigner.
set -euo pipefail
cd "$(dirname "$0")/.."
SDK=/opt/sb-mail-android-sdk
BT=$SDK/build-tools/35.0.0
export ANDROID_NDK_HOME=$SDK/ndk/27.2.12479018
export ANDROID_NDK=$ANDROID_NDK_HOME
ABIS=${ABIS:-"arm64-v8a x86_64"}
T=""; for a in $ABIS; do T="$T -t $a"; done
PHX_VERSION_CODE=$(git rev-list --count HEAD)
# nom de version : celui du dépôt Fenix (Cargo.toml racine)
PHX_VERSION_NAME=$(sed -n 's/^version = "\([^"]*\)"/\1/p' ../Cargo.toml | head -n1)
export PHX_VERSION_CODE PHX_VERSION_NAME
cargo ndk -P 26 $T -o target/jniLibs build --release -p phx-android
OUT=target/apk; rm -rf $OUT; mkdir -p $OUT/lib
$BT/aapt2 compile --dir android/res -o $OUT/res.zip
sed -E "s/android:versionCode=\"[0-9]+\"/android:versionCode=\"$PHX_VERSION_CODE\"/; s/android:versionName=\"[^\"]+\"/android:versionName=\"$PHX_VERSION_NAME\"/" android/AndroidManifest.xml > "$OUT/AndroidManifest.xml"
$BT/aapt2 link -o $OUT/base.apk -I $SDK/platforms/android-36/android.jar --manifest "$OUT/AndroidManifest.xml" $OUT/res.zip --auto-add-overlay
# code Java (activité, médias, galerie, mises à jour) : javac → d8 → classes.dex
mkdir -p $OUT/java
javac -source 8 -target 8 -nowarn -cp $SDK/platforms/android-36/android.jar -Xlint:none -d $OUT/java $(find android/java -name '*.java')
$BT/d8 --release --min-api 26 --lib $SDK/platforms/android-36/android.jar --output $OUT $(find $OUT/java -name '*.class')
(cd $OUT && zip -q base.apk classes.dex)
for a in $ABIS; do mkdir -p $OUT/lib/$a; cp target/jniLibs/$a/libphoenix.so $OUT/lib/$a/; done
(cd $OUT && zip -q -0 -r base.apk lib)
$BT/zipalign -f -P 16 4 $OUT/base.apk $OUT/aligned.apk
$BT/apksigner sign --ks ~/.android/debug.keystore --ks-pass pass:android --key-pass pass:android --out $OUT/fenix.apk $OUT/aligned.apk
ls -la $OUT/fenix.apk
