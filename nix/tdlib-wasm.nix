# TDLib static libraries for wasm, built with nix/emscripten.nix, so Rust
# (crates/telegram-web on wasm32-unknown-emscripten) links TDLib directly.
# td_wasm.js/.wasm are built too, as a link check of the libraries.
{
  stdenv,
  cmake,
  gperf,
  ninja,
  python3,
  emscripten,
  opensslWasm,
  tdlibSrc,
  tdlibVersion,
}:
stdenv.mkDerivation {
  pname = "tdlib-wasm";
  version = tdlibVersion;
  src = tdlibSrc;
  # A file's modification time on WasmFS's OPFS changes at every page load;
  # TDLib would download every file again and never resume an upload.
  patches = [./tdlib-wasm-opfs-mtime.patch];

  nativeBuildInputs = [cmake gperf ninja python3 emscripten];
  dontConfigure = true;
  # wasm objects; the host strip does not understand them.
  dontStrip = true;
  CMAKE_POLICY_VERSION_MINIMUM = "3.5";

  buildPhase = ''
    runHook preBuild
    export HOME=$TMPDIR

    mkdir -p build/generate build/wasm
    (cd build/generate && cmake -G Ninja -DTD_GENERATE_SOURCE_FILES=ON ../..)
    cmake --build build/generate

    # CMake's link-based probes
    # (FindThreads, the C++17 flag check) fail under emscripten in the sandbox.
    mkdir -p $TMPDIR/cmake
    cat > $TMPDIR/cmake/FindThreads.cmake <<'EOF'
    set(Threads_FOUND TRUE)
    set(CMAKE_THREAD_LIBS_INIT "")
    set(CMAKE_USE_PTHREADS_INIT 1)
    set(CMAKE_HAVE_LIBC_PTHREAD 1)
    if(NOT TARGET Threads::Threads)
      add_library(Threads::Threads INTERFACE IMPORTED)
    endif()
    EOF

    (cd build/wasm && env -u CC -u CXX -u CFLAGS -u CXXFLAGS -u LDFLAGS \
      -u CMAKE_INCLUDE_PATH -u CMAKE_LIBRARY_PATH -u CMAKE_PREFIX_PATH \
      emcmake cmake -G Ninja -DCMAKE_BUILD_TYPE=MinSizeRel \
        -DCMAKE_MODULE_PATH=$TMPDIR/cmake \
        -DCMAKE_TRY_COMPILE_TARGET_TYPE=STATIC_LIBRARY \
        -DHAVE_STD17=TRUE -DCMAKE_CXX_FLAGS=-std=c++17 \
        -DTD_ENABLE_LTO=OFF -DBUILD_TESTING=OFF \
        -DOPENSSL_FOUND=1 -DOPENSSL_ROOT_DIR=${opensslWasm} \
        -DOPENSSL_INCLUDE_DIR=${opensslWasm}/include \
        -DOPENSSL_CRYPTO_LIBRARY=${opensslWasm}/lib/libcrypto.a \
        -DOPENSSL_SSL_LIBRARY=${opensslWasm}/lib/libssl.a \
        "-DOPENSSL_LIBRARIES=${opensslWasm}/lib/libssl.a;${opensslWasm}/lib/libcrypto.a" \
        -DOPENSSL_VERSION=1.1.0l ../..) || {
      grep -n -E 'error:|FAILED|exit code|fatal' build/wasm/CMakeFiles/CMakeConfigureLog.yaml | head -40 || true
      exit 1
    }
    cmake --build build/wasm --target td_wasm
    runHook postBuild
  '';

  installPhase = ''
    mkdir -p $out/lib $out/include $out/js
    find build/wasm -name '*.a' -exec cp {} $out/lib/ \;
    cp ${opensslWasm}/lib/*.a $out/lib/
    cp build/wasm/td_wasm.js build/wasm/td_wasm.wasm $out/js/
    # Generated headers (config.h, tdjson_export.h) keep their build paths.
    (cd build/wasm && find . -name '*.h' -exec cp --parents {} $out/include/ \;)
    emcc --version | head -1 > $out/emscripten-version.txt
  '';
}
