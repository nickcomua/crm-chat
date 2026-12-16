# Native stand-ins for the NDK's and build tools' programs, so the Android app
# builds on an aarch64-linux host. Google ships them for x86_64 hosts only.
#
# - Compilers: nixpkgs' clang and lld, the NDK's clang major version, with the
#   NDK's sysroot and clang runtime libraries (compiler-rt, libunwind). Named
#   like the NDK's, so nix/android-app.nix uses them as is.
# - aapt2: the SDK's x86_64 binary run by qemu-x86_64 with an x86_64 glibc
#   from the binary cache. There is no binfmt here, so call the loader
#   directly.
{
  lib,
  linkFarm,
  symlinkJoin,
  writeShellScriptBin,
  llvmPackages_21,
  qemu-user,
  android,
  # glibc and libgcc_s (aapt2 needs it) for x86_64, from x86_64-linux's nixpkgs.
  glibcX86,
  gccLibX86,
}: let
  ndkPrebuilt = "${android.ndk}/toolchains/llvm/prebuilt/linux-x86_64";
  clang = llvmPackages_21.clang-unwrapped;
  inherit (llvmPackages_21) lld llvm;
  clangMajor = lib.versions.major clang.version;
  # clang's own headers: the NDK's clang is a snapshot from before the release,
  # and its arm_neon.h does not compile with another build's builtins. The
  # Android runtime libraries (compiler-rt, libunwind) are the NDK's.
  resourceDir = linkFarm "android-clang-resource-dir" {
    include = "${lib.getLib clang}/lib/clang/${clangMajor}/include";
    lib = "${ndkPrebuilt}/lib/clang/${clangMajor}/lib";
  };
  api = toString android.minSdk;
  # 16 KB pages, which Android 15 devices may use; the NDK's clang defaults
  # to this for arm64, upstream clang may not.
  compiler = target: driver:
    writeShellScriptBin "${target}${api}-${driver}" ''
      exec ${clang}/bin/${driver} --target=${target}${api} \
        --sysroot=${ndkPrebuilt}/sysroot -resource-dir=${resourceDir} \
        --ld-path=${lld}/bin/ld.lld -Wl,-z,max-page-size=16384 \
        -Wno-unused-command-line-argument "$@"
    '';
  targets = ["aarch64-linux-android" "x86_64-linux-android"];
  tools = symlinkJoin {
    name = "android-ndk-native-tools";
    paths = lib.concatMap (target: [(compiler target "clang") (compiler target "clang++")]) targets;
    postBuild = "ln -s ${llvm}/bin/llvm-ar ${llvm}/bin/llvm-strip $out/bin/";
  };
in {
  # Stands in for the NDK's toolchains/llvm/prebuilt/linux-x86_64/bin, as far
  # as nix/android-app.nix uses it.
  bin = "${tools}/bin";
  # Gradle takes only a file named exactly "aapt2".
  aapt2 = "${writeShellScriptBin "aapt2" ''
    exec ${qemu-user}/bin/qemu-x86_64 ${glibcX86}/lib/ld-linux-x86-64.so.2 \
      --library-path ${glibcX86}/lib:${gccLibX86}/lib:${android.buildTools}/lib64 \
      ${android.buildTools}/aapt2 "$@"
  ''}/bin/aapt2";
}
