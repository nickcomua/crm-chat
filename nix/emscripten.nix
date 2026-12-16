# Emscripten 6.0.13 from the official emsdk binary release, with its system
# library cache prebuilt in the store.
#
# nixpkgs stops at 6.0.9. wasm-bindgen's emscripten target needs 6.0.10 or
# newer, so this takes the same route as nix/emscripten.nix: fetch the
# emscripten-releases build that emsdk would install, by hash, and patch it.
#
# nix/emscripten-wasmfs-sockets.patch adds WasmFS sockets, blocking poll and
# sync-access-handle OPFS, so the web client can use WasmFS with OPFS instead
# of the legacy filesystem. The patch says what each part is and its upstream
# status. It is applied before the cache is built, so libwasmfs is built from
# the patched sources.
#
# The cache (libc, libc++, compiler-rt, the zlib port, ...) is built once
# here and frozen (FROZEN_CACHE). Every derivation that uses this compiler
# reads it from the store instead of rebuilding or copying it, so builds stay
# offline, reproducible and substitutable from a binary cache. A link that
# needs a library variant missing from `cacheTargets` fails with a clear
# "FROZEN_CACHE is set" error; add the variant here.
{
  stdenv,
  lib,
  fetchurl,
  python3,
  nodejs,
  zlib,
  libxml2,
  ncurses,
  autoPatchelfHook,
}: let
  version = "6.0.13";
  # emsdk's emscripten-releases-tags.json: "6.0.13".
  releasesHash = "eb132757325583b787fe9414b09afea9442b72ad";
  # emsdk publishes one binary release per Linux architecture.
  inherit (stdenv.hostPlatform) system;
  binariesBySystem = {
    x86_64-linux = {
      file = "wasm-binaries.tar.xz";
      hash = "sha256-zaaAEBL/MxmlOREYJu0CqavX7/E1wu8mHIlByvWjdj4=";
    };
    aarch64-linux = {
      file = "wasm-binaries-arm64.tar.xz";
      hash = "sha256-GM0bnfDvG2w1ZI0kz/yFljdKnAL5Q86OHSz0aN5QM7U=";
    };
  };
  binaries =
    binariesBySystem.${system}
    or (throw "emscripten: no emsdk binary release for ${system}");
  # The zlib port, pinned to the version tools/ports/zlib.py names. The build
  # is offline, so it is seeded into the ports cache with the
  # `.emscripten_url` marker emscripten checks before downloading.
  zlibUrl = "https://github.com/madler/zlib/archive/refs/tags/v1.3.2.tar.gz";
  zlibPort = fetchurl {
    url = zlibUrl;
    hash = "sha256-uZoLhsC6k2DsfnjE8eQ7HL3x5pNsj6D2g1wM1pSklaE=";
  };
in
  stdenv.mkDerivation {
    pname = "emscripten";
    inherit version;

    src = fetchurl {
      url = "https://storage.googleapis.com/webassembly/emscripten-releases-builds/linux/${releasesHash}/${binaries.file}";
      inherit (binaries) hash;
    };

    nativeBuildInputs = [autoPatchelfHook python3 nodejs];
    buildInputs = [
      stdenv.cc.cc.lib
      zlib
      libxml2
      ncurses
    ];

    dontConfigure = true;
    sourceRoot = "install";

    # Patch ELF interpreters before buildPhase runs clang via embuilder.
    buildPhase = ''
      runHook preBuild
      mkdir -p $out
      cp -r . $out/
      autoPatchelf $out/bin $out/lib
      patch -d $out/emscripten -p1 < ${./emscripten-wasmfs-sockets.patch}

      printf '%s\n' '${version}' > $out/emscripten/emscripten-version.txt
      writeConfig() {
        cat > $out/emscripten/.emscripten <<EOF
      LLVM_ROOT = '$out/bin'
      BINARYEN_ROOT = '$out'
      NODE_JS = '${nodejs}/bin/node'
      EMSCRIPTEN_ROOT = '$out/emscripten'
      CACHE = '$out/emscripten/cache'
      FROZEN_CACHE = $1
      EOF
      }
      writeConfig False
      export EM_CONFIG=$out/emscripten/.emscripten
      export HOME=$TMPDIR

      mkdir -p $out/emscripten/cache/ports/zlib
      tar -xzf ${zlibPort} -C $out/emscripten/cache/ports/zlib
      printf '%s\n' '${zlibUrl}' > $out/emscripten/cache/ports/zlib/.emscripten_url

      # embuilder's MINIMAL CI set (every libc/libc++/libunwind exception
      # variant, compiler-rt, sockets, stubs) without `bullet`, a port that
      # downloads. Read from embuilder.py so it follows the pinned version.
      targets=$(sed -n '/^MINIMAL_TASKS = \[/,/^\]/p' $out/emscripten/embuilder.py \
        | grep -o "'[^']*'" | tr -d "'" | grep -vx bullet)
      # The release ships a prebuilt cache. Rebuild every variant it has of the
      # libraries compiled from patched sources (WasmFS, standalone.c), so no
      # stale unpatched copy is left behind.
      cachelib=$out/emscripten/cache/sysroot/lib/wasm32-emscripten
      patched=$(cd $cachelib && ls libwasmfs*.a libstandalonewasm*.a \
        | grep -v -e '^libwasmfs_no_fs\.a$' -e '^libwasmfs_noderawfs\.a$' \
        | sed 's/\.a$//')
      (cd $cachelib && for lib in $patched; do rm "$lib.a"; done)
      ${python3.interpreter} $out/emscripten/embuilder.py build $targets zlib $patched
      rm -f $out/emscripten/cache/cache.lock
      writeConfig True
      runHook postBuild
    '';

    installPhase = ''
      runHook preInstall
      mkdir -p $out/nix-support
      printf '%s\n' \
        "export EM_CONFIG=$out/emscripten/.emscripten" \
        "export PATH=$out/emscripten:$out/bin:${python3}/bin:${nodejs}/bin:\$PATH" \
        > $out/nix-support/setup-hook
      runHook postInstall
    '';

    # The prebuilt clang/wasm-ld are already stripped release binaries.
    dontStrip = true;

    meta = {
      description = "Emscripten ${version} (emsdk release) with a prebuilt, frozen system library cache";
      homepage = "https://emscripten.org/";
      license = lib.licenses.mit;
      platforms = ["x86_64-linux" "aarch64-linux"];
    };
  }
