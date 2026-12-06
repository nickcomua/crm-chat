# One static archive, lib/libtdwasm.a, for Rust on wasm32-unknown-emscripten:
# every TDLib library, OpenSSL, and a shim for TDLib's scheduler timeout.
#
# tdlib-rs links it from its build script (TDLIB_WASM_DIR). A dependency's
# build script can only emit `-l` flags, not `--start-group`, and TDLib's
# archives depend on each other in cycles, so they are merged into one.
# Kept apart from tdlib-wasm-static.nix so the shim never rebuilds TDLib.
{
  stdenv,
  emscripten,
  tdlibWasm,
  tdlibSrc,
}:
stdenv.mkDerivation {
  pname = "tdlib-wasm-archive";
  inherit (tdlibWasm) version;
  dontUnpack = true;
  nativeBuildInputs = [emscripten];

  buildPhase = ''
    runHook preBuild
    export HOME=$TMPDIR
    cat > shim.cpp <<'EOF'
    // td_emscripten_get_timeout from td/telegram/td_emscripten.cpp, under a
    // name that does not clash with td_wasm's exports.
    #include "td/actor/ConcurrentScheduler.h"
    extern "C" double crm_td_main_timeout() {
      return td::ConcurrentScheduler::emscripten_get_main_timeout();
    }
    EOF
    em++ -std=c++17 -Os -c shim.cpp -o crm_td_shim.o \
      -I${tdlibSrc} -I${tdlibSrc}/tdactor -I${tdlibSrc}/tdutils \
      -I${tdlibWasm}/include -I${tdlibWasm}/include/tdutils

    {
      echo "create libtdwasm.a"
      for lib in ${tdlibWasm}/lib/*.a; do echo "addlib $lib"; done
      echo "addmod crm_td_shim.o"
      echo "save"
      echo "end"
    } > merge.mri
    emar -M < merge.mri
    emranlib libtdwasm.a
    runHook postBuild
  '';

  installPhase = ''
    mkdir -p $out/lib
    cp libtdwasm.a $out/lib/
  '';
}
