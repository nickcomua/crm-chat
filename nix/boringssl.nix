# BoringSSL, the one TLS and crypto library of the app (docs/plans/client-identity.md).
#
# The source is the BoringSSL that the `btls-sys` crate vendors, with the
# crate's own patches (Chrome's extension order, ALPS, certificate
# compression, post-quantum key shares), so the build is exactly the one
# `btls` (and `wreq` on top of it) expects. Cargo links this build through
# BORING_BSSL_PATH and BORING_BSSL_INCLUDE_PATH instead of compiling its own
# copy, and TDLib links the same libraries in place of OpenSSL.
#
# Our own patch (boringssl-chrome.patch) adds the few ClientHello parts of
# Chrome 159 the vendored BoringSSL lacks.
#
# Static libraries, position-independent: they go into the Rust binaries and
# into libtdjson.so, which hides them (nix/tdlib.nix).
#
# For an Android ABI, pass `androidTarget` (aarch64-linux-android,
# x86_64-linux-android) and `ndkBin`: the NDK's toolchains/llvm/prebuilt/
# linux-x86_64/bin, or its native stand-ins on aarch64 (nix/android-arm.nix).
{
  lib,
  stdenv,
  stdenvNoCC,
  fetchurl,
  cmake,
  ninja,
  perl,
  git,
  androidTarget ? null,
  ndkBin ? null,
  androidApi ? 24,
}: let
  # Cargo.lock's btls-sys; keep the two in step (`btls-sys` there must be
  # this version, or the bindings and the library disagree).
  version = "0.5.6";
  android = androidTarget != null;
  processor =
    {
      "aarch64-linux-android" = "aarch64";
      "x86_64-linux-android" = "x86_64";
    }.${
      androidTarget
    } or null;
  mkDerivation =
    if android
    then stdenvNoCC.mkDerivation
    else stdenv.mkDerivation;
in
  mkDerivation {
    pname =
      if android
      then "boringssl-${androidTarget}"
      else "boringssl";
    version = "btls-sys-${version}";

    src = fetchurl {
      name = "btls-sys-${version}.tar.gz";
      url = "https://static.crates.io/crates/btls-sys/btls-sys-${version}.crate";
      sha256 = "9b1b8638a2e1c38a5ae4efa90ae57e643baec35a30d03fc5b399b893adc4954b";
    };

    nativeBuildInputs = [cmake ninja perl git];

    # The crate applies these with `git apply` in this order (build/main.rs,
    # ensure_patches_applied); the underscore-wildcards patch is a feature we
    # do not enable.
    postPatch = ''
      cd deps/boringssl
      for p in boring-pq boringssl boringssl-loongarch boringssl-windows; do
        git apply -v --whitespace=fix ../../patches/$p.patch
      done
      # Ours: what Chrome sends and this BoringSSL does not yet, behind
      # GREASE (only the Chrome profile enables it): a GREASE signature
      # algorithm, extra advertised ones (ML-DSA), and Chrome's trust anchor
      # IDs (SSL_set_chrome_client_hello_extras, crates/chrome-net).
      git apply -v ${./boringssl-chrome.patch}
      # nixpkgs builds with _FORTIFY_SOURCE, and GCC then warns where upstream
      # (clang, no fortify) does not; warnings stay warnings.
      substituteInPlace CMakeLists.txt --replace-fail '"-Werror ' '"'
    '';

    dontUseCmakeConfigure = true;
    # Android binaries: the host's strip and patchelf must not touch them.
    dontFixup = android;

    buildPhase = ''
      runHook preBuild
      cmake -S . -B build -G Ninja \
        -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_POSITION_INDEPENDENT_CODE=ON \
        ${lib.optionalString android ''
        -DCMAKE_SYSTEM_NAME=Linux \
        -DCMAKE_SYSTEM_PROCESSOR=${processor} \
        -DCMAKE_C_COMPILER=${ndkBin}/${androidTarget}${toString androidApi}-clang \
        -DCMAKE_CXX_COMPILER=${ndkBin}/${androidTarget}${toString androidApi}-clang++ \
        -DCMAKE_ASM_COMPILER=${ndkBin}/${androidTarget}${toString androidApi}-clang \
        -DCMAKE_AR=${ndkBin}/llvm-ar \
        -DCMAKE_C_FLAGS="-ffunction-sections -fdata-sections" \
        -DCMAKE_CXX_FLAGS="-ffunction-sections -fdata-sections" \
      ''}
      cmake --build build --target ssl crypto
      runHook postBuild
    '';

    installPhase = ''
      runHook preInstall
      mkdir -p $out/lib
      cp build/libssl.a build/libcrypto.a $out/lib/
      cp -r include $out/include
      runHook postInstall
    '';

    meta = {
      description = "BoringSSL as btls-sys ${version} vendors and patches it";
      homepage = "https://boringssl.googlesource.com/boringssl";
      license = with lib.licenses; [asl20 isc mit];
      platforms = lib.platforms.linux;
    };
  }
