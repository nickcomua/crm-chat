# TDLib's JSON interface, libtdjson.so, for one Android ABI. The flags follow
# TDLib's example/android/build-tdlib.sh with TDLIB_INTERFACE=JSON: OpenSSL
# and libc++ are linked in statically, and the library is stripped. The Rust
# client links it dynamically and the APK ships it next to the app's library.
#
# A cross build cannot run TDLib's code generators, so a native configure of
# the same source generates them first (TD_GENERATE_SOURCE_FILES). The cross
# build uses the SDK's CMake (nix/android-sdk.nix).
{
  stdenv,
  cmake,
  gperf,
  ninja,
  android,
  opensslAndroid,
  abi,
  tdlibSrc,
  tdlibVersion,
}:
stdenv.mkDerivation {
  pname = "tdlib-android-${abi}";
  version = tdlibVersion;
  src = tdlibSrc;

  nativeBuildInputs = [
    cmake
    gperf
    ninja
  ];

  dontUseCmakeConfigure = true;
  dontUseNinjaBuild = true;
  dontUseNinjaInstall = true;
  # Android binaries: the host's strip and patchelf must not touch them.
  dontFixup = true;

  buildPhase = ''
    runHook preBuild
    cmake -S example/android -B build-native -G Ninja \
      -DTD_ANDROID_JSON=ON -DTD_GENERATE_SOURCE_FILES=ON
    cmake --build build-native

    ${android.cmake}/cmake -S example/android -B build-android -G Ninja \
      -DCMAKE_TOOLCHAIN_FILE=${android.ndk}/build/cmake/android.toolchain.cmake \
      -DANDROID_ABI=${abi} \
      -DANDROID_PLATFORM=android-${toString android.minSdk} \
      -DANDROID_STL=c++_static \
      -DOPENSSL_ROOT_DIR=${opensslAndroid} \
      -DCMAKE_BUILD_TYPE=RelWithDebInfo \
      -DTD_ANDROID_JSON=ON
    ${android.cmake}/cmake --build build-android --target tdjson
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    mkdir -p $out/lib
    ${android.ndk}/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip \
      --strip-debug --strip-unneeded \
      build-android/td/libtdjson.so -o $out/lib/libtdjson.so
    runHook postInstall
  '';
}
