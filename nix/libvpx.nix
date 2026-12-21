# libvpx, its 8-bit VP9 encoder and decoder alone, as one static library:
# video stickers (WebM with transparency) are read and written with it
# (crates/stickers). BSD licence.
#
# The same source as nixpkgs' libvpx, built small: no VP8, no high bit depth,
# no tools, no threads of its own. Cargo links it through CRM_CHAT_VPX_LIB
# and CRM_CHAT_VPX_INCLUDE.
#
# For an Android ABI, pass `androidTarget` and `ndkBin` as nix/boringssl.nix
# takes them.
{
  lib,
  stdenv,
  stdenvNoCC,
  libvpx,
  perl,
  nasm,
  androidTarget ? null,
  ndkBin ? null,
  androidApi ? 24,
}: let
  android = androidTarget != null;
  # Android as plain Linux: libvpx's own Android target links its configure
  # checks statically, which the NDK's libc does not take from every linker.
  # Assembly where the ABI promises what it uses. x86_64 Android (Waydroid,
  # the emulator) takes plain C: its run-time CPU detection needs a part of
  # the NDK the build does not have.
  target =
    if androidTarget == "aarch64-linux-android"
    then "arm64-linux-gcc"
    else if android
    then "generic-gnu"
    else if stdenv.hostPlatform.isAarch64
    then "arm64-linux-gcc"
    else if stdenv.hostPlatform.isx86_64
    then "x86_64-linux-gcc"
    else "generic-gnu";
  mkDerivation =
    if android
    then stdenvNoCC.mkDerivation
    else stdenv.mkDerivation;
  clang = "${ndkBin}/${androidTarget}${toString androidApi}-clang";
in
  mkDerivation {
    pname =
      if android
      then "libvpx-vp9-${androidTarget}"
      else "libvpx-vp9";
    inherit (libvpx) version src;

    nativeBuildInputs = [perl] ++ lib.optional (target == "x86_64-linux-gcc") nasm;

    postPatch = "patchShebangs --build .";

    dontFixup = android;
    enableParallelBuilding = true;

    configurePhase = ''
      runHook preConfigure
      ${lib.optionalString android ''
        export CC=${clang} CXX=${clang}++ LD=${clang} AS=${clang}
        export AR=${ndkBin}/llvm-ar NM=${ndkBin}/llvm-nm STRIP=${ndkBin}/llvm-strip
      ''}
      ${lib.optionalString (target == "x86_64-linux-gcc") ''
        # stdenv names binutils here: libvpx links with -m64, which only gcc
        # takes, and its assembly is for nasm.
        export LD=$CC AS=nasm
      ''}
      ./configure --target=${target} --prefix=$out \
        --enable-static --disable-shared --enable-pic --enable-small \
        --disable-vp8 --enable-vp9 --disable-vp9-highbitdepth \
        --disable-examples --disable-tools --disable-docs --disable-unit-tests \
        --disable-webm-io --disable-libyuv --disable-install-bins \
        --disable-install-srcs --disable-debug-libs --disable-postproc \
        --disable-vp9-temporal-denoising --disable-multithread \
        ${lib.optionalString android "--disable-runtime-cpu-detect --extra-cflags='-ffunction-sections -fdata-sections'"} \
        ${lib.optionalString (android && target == "arm64-linux-gcc") "--disable-neon-dotprod --disable-neon-i8mm --disable-sve --disable-sve2"} \
        || { tail -40 config.log; exit 1; }
      runHook postConfigure
    '';

    meta = {
      description = "libvpx's VP9 encoder and decoder as a static library";
      homepage = "https://www.webmproject.org/code/";
      license = lib.licenses.bsd3;
      platforms = lib.platforms.linux;
    };
  }
