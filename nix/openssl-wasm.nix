# OpenSSL 1.1.0l static libraries for wasm, built with nix/emscripten.nix.
# The Configure line is TDLib's example/web/build-openssl.sh.
{
  stdenv,
  fetchurl,
  perl,
  emscripten,
}:
stdenv.mkDerivation {
  pname = "openssl-wasm";
  version = "1.1.0l";

  src = fetchurl {
    url = "https://github.com/openssl/openssl/archive/refs/tags/OpenSSL_1_1_0l.tar.gz";
    hash = "sha256-4qzwz1jZv/K0Ly3ArueTQMj/4sXkXTykUz3V1PV3Wx0=";
  };

  nativeBuildInputs = [perl emscripten];
  dontStrip = true;

  preConfigure = ''
    export HOME=$TMPDIR
    sed -i "1s|.*|#!${perl}/bin/perl|" Configure
  '';

  configurePhase = ''
    runHook preConfigure
    emconfigure ./Configure linux-generic32 no-shared no-threads no-dso no-engine no-unit-test no-ui no-asm
    sed -i.bak 's/CROSS_COMPILE=.*/CROSS_COMPILE=/g' Makefile
    sed -i.bak 's/-ldl //g' Makefile
    sed -i.bak 's/-O3/-Os/g' Makefile
    runHook postConfigure
  '';

  buildPhase = ''
    runHook preBuild
    emmake make depend
    emmake make -j ''${NIX_BUILD_CORES:-1} build_libs
    runHook postBuild
  '';

  installPhase = ''
    mkdir -p $out/lib $out/include
    cp libcrypto.a libssl.a $out/lib/
    cp -r include/. $out/include/
  '';
}
