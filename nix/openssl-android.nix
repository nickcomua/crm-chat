# OpenSSL as static libraries for one Android ABI, built with the NDK's clang
# the way TDLib's example/android/build-openssl.sh does. TDLib links them into
# libtdjson.so. stdenvNoCC: OpenSSL's Configure would otherwise pick up the
# host compiler from $CC.
{
  stdenvNoCC,
  openssl,
  perl,
  android,
  abi,
}: let
  target =
    {
      "arm64-v8a" = "android-arm64";
      "x86_64" = "android-x86_64";
    }.${
      abi
    };
in
  stdenvNoCC.mkDerivation {
    pname = "openssl-android-${abi}";
    inherit (openssl) version src;

    nativeBuildInputs = [perl];

    # Android binaries: the host's strip and patchelf must not touch them.
    dontFixup = true;

    configurePhase = ''
      runHook preConfigure
      export ANDROID_NDK_ROOT=${android.ndk}
      export PATH=$ANDROID_NDK_ROOT/toolchains/llvm/prebuilt/linux-x86_64/bin:$PATH
      patchShebangs Configure
      LDFLAGS=-Wl,-z,max-page-size=16384 ./Configure ${target} \
        no-shared no-tests no-docs no-apps \
        -U__ANDROID_API__ -D__ANDROID_API__=${toString android.minSdk} \
        --prefix=$out --libdir=lib
      sed -i 's/-O3/-O3 -ffunction-sections -fdata-sections/g' Makefile
      runHook postConfigure
    '';

    buildPhase = ''
      runHook preBuild
      make -j$NIX_BUILD_CORES build_libs
      runHook postBuild
    '';

    installPhase = ''
      runHook preInstall
      make install_dev
      rm -rf $out/lib/pkgconfig $out/lib/cmake
      runHook postInstall
    '';
  }
