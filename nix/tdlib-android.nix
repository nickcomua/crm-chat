# TDLib's JSON interface, libtdjson.so, for one Android ABI. The flags follow
# TDLib's example/android/build-tdlib.sh with TDLIB_INTERFACE=JSON: the TLS
# library and libc++ are linked in statically, and the library is stripped.
# The TLS library is BoringSSL, the build the Rust side links for the same
# ABI (nix/boringssl.nix), its symbols kept inside libtdjson.so. The Rust
# client links it dynamically and the APK ships it next to the app's library.
#
# A cross build cannot run TDLib's code generators, so a native configure of
# the same source generates them first (TD_GENERATE_SOURCE_FILES). The cross
# build uses the SDK's CMake (nix/android-sdk.nix). On aarch64, where Google
# ships neither, `ndk` and `cmakeBin` are native stand-ins (nix/android-arm.nix).
{
  stdenv,
  cmake,
  gperf,
  ninja,
  android,
  boringsslAndroid,
  abi,
  tdlibSrc,
  tdlibVersion,
  ndk ? android.ndk,
  cmakeBin ? android.cmake,
  # The sysroot's name for the ABI.
  androidTarget,
}: let
  # Named outright: nixpkgs' CMake does not search the sysroot's /usr.
  sysroot = "${ndk}/toolchains/llvm/prebuilt/linux-x86_64/sysroot";
in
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

      ${cmakeBin}/cmake -S example/android -B build-android -G Ninja \
        -DCMAKE_TOOLCHAIN_FILE=${ndk}/build/cmake/android.toolchain.cmake \
        -DANDROID_ABI=${abi} \
        -DANDROID_PLATFORM=android-${toString android.minSdk} \
        -DANDROID_STL=c++_static \
        -DZLIB_INCLUDE_DIR=${sysroot}/usr/include \
        -DZLIB_LIBRARY=${sysroot}/usr/lib/${androidTarget}/${toString android.minSdk}/libz.so \
        -DOPENSSL_ROOT_DIR=${boringsslAndroid} \
        -DOPENSSL_INCLUDE_DIR=${boringsslAndroid}/include \
        -DOPENSSL_CRYPTO_LIBRARY=${boringsslAndroid}/lib/libcrypto.a \
        -DOPENSSL_SSL_LIBRARY=${boringsslAndroid}/lib/libssl.a \
        -DCMAKE_SHARED_LINKER_FLAGS=-Wl,--exclude-libs,libcrypto.a:libssl.a \
        -DCMAKE_BUILD_TYPE=RelWithDebInfo \
        -DTD_ANDROID_JSON=ON
      ${cmakeBin}/cmake --build build-android --target tdjson
      runHook postBuild
    '';

    installPhase = ''
      runHook preInstall
      mkdir -p $out/lib
      ${ndk}/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip \
        --strip-debug --strip-unneeded \
        build-android/td/libtdjson.so -o $out/lib/libtdjson.so
      runHook postInstall
    '';
  }
