# The Android app: the Tauri shell in desktop/ as one APK for arm64 phones and
# x86_64 (Waydroid, the emulator).
#
# Two pure steps:
#
# - `rustLibs.<abi>` is the Rust side, desktop/'s library (the same Tauri
#   commands and embedded page as the desktop app) built for Android with the
#   NDK and linked to TDLib (nix/tdlib-android.nix). Tauri's and wry's build
#   scripts also write the Kotlin glue and Gradle snippets that the Tauri CLI
#   would put into desktop/gen/android; this build keeps them.
# - The APK is the Gradle build of desktop/gen/android, flavour `universal`,
#   with those libraries and libtdjson.so in jniLibs. The Tauri CLI's own Rust
#   tasks are skipped. Gradle's downloads are pinned in
#   nix/android-gradle-deps.json through nixpkgs' mitm-cache. After changing
#   Gradle files or dependencies, regenerate it from the repository root:
#
#     nix build .#android.mitmCache.updateScript --accept-flake-config && ./result
#
#   and take out what lint asks for to say that a newer version is out: all of
#   https://maven.google.com (master-index, group-index) and play-sdk/index.
#   Google changes those files in place, so a pinned one cannot be fetched
#   again a few weeks later. Lint does without (`lasting` below).
#
# The APK is unsigned. `nix run .#android-install` signs it with a key kept
# outside the repository and installs it with adb.
{
  lib,
  stdenv,
  runCommand,
  zip,
  craneLib,
  gradle,
  jdk,
  # The dependency layer's source, and what the library compiles (only the
  # crates it needs real; flake.nix srcWith) with the same vendored crates.
  src,
  libSrc ? src,
  # The dependency layer's source as it is, where crane's own, with every
  # member of the workspace a stub, will not do: a dependency compiles
  # against one of them ([patch] in Cargo.toml).
  depsSrc ? null,
  cargoVendorDir ? null,
  # The library crates real and the app's crate a stub, for a layer between
  # the dependencies and the library. null: no such layer.
  libsSrc ? null,
  website,
  # The page with the inspector in it, for the debuggable builds.
  websiteInspect,
  android,
  # What the menu says this build is (web/src/build.ts), added to the APK
  # last as assets/crm-chat-build.txt so a new commit rebuilds nothing else.
  buildStamp ? "",
  # libtdjson.so per ABI, at <abi>/libtdjson.so.
  tdlibAndroid,
  # BoringSSL per Rust target (nix/boringssl.nix), which btls-sys links; the
  # same build TDLib links for that ABI.
  boringsslAndroid,
  # libvpx (VP9 alone) per Rust target (nix/libvpx.nix), for crates/stickers.
  libvpxAndroid,
  # libclang, for btls-sys's bindings.
  llvmPackages,
  abis,
  # For a build of one's own (flake.nix, `android.personal`): the app's extra
  # cargo features, what they need to build, and a word for the names of
  # everything built with them.
  features ? [],
  extraNativeBuildInputs ? [],
  variant ? "",
  # The NDK's compilers and LLVM tools, and the SDK's aapt2. An aarch64 host
  # passes native stand-ins (nix/android-arm.nix).
  ndkBin ? "${android.ndk}/toolchains/llvm/prebuilt/linux-x86_64/bin",
  aapt2Path ? "${android.home}/build-tools/${android.buildToolsVersion}/aapt2",
}: let
  # Gradle's downloads, once none is of a file that Google changes in place.
  lasting = file: let
    downloads = lib.importJSON file;
    changing =
      lib.filter (lib.hasPrefix "play-sdk/index") (lib.attrNames (downloads."https://dl.google.com" or {}))
      ++ lib.attrNames (downloads."https://maven.google.com" or {});
  in
    lib.throwIf (changing != [])
    "${toString file}: take out ${toString changing} (see the top of android-app.nix)"
    file;

  # Rust target, and the names desktop/gen/android's RustPlugin.kt uses.
  abiInfo = {
    "arm64-v8a" = {
      rustTarget = "aarch64-linux-android";
      arch = "arm64";
      target = "aarch64";
    };
    "x86_64" = {
      rustTarget = "x86_64-linux-android";
      arch = "x86_64";
      target = "x86_64";
    };
  };
  capitalize = s: lib.toUpper (lib.substring 0 1 s) + lib.substring 1 (-1) s;

  tauriConfig = lib.importJSON ../desktop/tauri.conf.json;
  inherit ((lib.importJSON ../desktop/tauri.android.conf.json)) identifier;
  packageDir = builtins.replaceStrings ["."] ["/"] identifier;
  libName = "crm_chat_desktop_lib";
  inherit (tauriConfig) version;
  # The Tauri CLI's formula: major * 1000000 + minor * 1000 + patch.
  versionCode = let
    parts = map lib.toInt (lib.splitString "." version);
  in
    builtins.elemAt parts 0 * 1000000 + builtins.elemAt parts 1 * 1000 + builtins.elemAt parts 2;

  rustLibFor = site: abi: let
    inherit (abiInfo.${abi}) rustTarget;
    envTarget = builtins.replaceStrings ["-"] ["_"] rustTarget;
    clang = "${ndkBin}/${rustTarget}${toString android.minSdk}-clang";
    cargoArgs = {
      inherit src version;
      pname = "crm-chat-android-lib${variant}-${abi}";
      nativeBuildInputs = extraNativeBuildInputs;
      strictDeps = true;
      doCheck = false;
      # custom-protocol: serve the embedded page, not the dev server's URL.
      # `cargo tauri build` turns it on for the desktop app.
      cargoExtraArgs = "--locked -p crm-chat-desktop --lib --features ${lib.concatStringsSep "," (["tauri/custom-protocol"] ++ features)}";
      # Only the build is cached; `cargo check` would compile everything twice.
      cargoCheckCommand = "true";
      CARGO_BUILD_TARGET = rustTarget;
      "CARGO_TARGET_${lib.toUpper envTarget}_LINKER" = clang;
      "CC_${envTarget}" = clang;
      "CXX_${envTarget}" = "${clang}++";
      "AR_${envTarget}" = "${ndkBin}/llvm-ar";
      # btls-sys: link this BoringSSL instead of building one, and generate
      # its bindings against the NDK's sysroot (found from the NDK home).
      # libc++ is linked in statically, as TDLib links it.
      "BORING_BSSL_PATH_${envTarget}" = "${boringsslAndroid.${rustTarget}}";
      "BORING_BSSL_INCLUDE_PATH_${envTarget}" = "${boringsslAndroid.${rustTarget}}/include";
      "BORING_BSSL_RUST_CPPLIB_${envTarget}" = "c++_static";
      "CRM_CHAT_VPX_LIB_${envTarget}" = "${libvpxAndroid.${rustTarget}}/lib";
      "CRM_CHAT_VPX_INCLUDE_${envTarget}" = "${libvpxAndroid.${rustTarget}}/include";
      # libc++_static.a leaves the C++ ABI to libc++abi.a.
      "CARGO_TARGET_${lib.toUpper envTarget}_RUSTFLAGS" = "-Clink-arg=-lc++abi";
      "ANDROID_NDK_HOME_${envTarget}" = "${android.ndk}";
      LIBCLANG_PATH = "${lib.getLib llvmPackages.libclang}/lib";
      TDLIB_ANDROID_DIR = tdlibAndroid;
      # Tauri's and wry's build scripts write the Kotlin glue and Gradle
      # snippets only while these are set. They run in the dependency build,
      # which keeps what they wrote (deps below); the final build starts from
      # that copy, so the scripts find the files they recorded and neither
      # they nor tauri, wry and tauri-runtime-wry run or compile again.
      preBuild = ''
        export ANDROID_GEN=$NIX_BUILD_TOP/android-gen
        mkdir -p $ANDROID_GEN/kotlin $ANDROID_GEN/project/app
        export WRY_ANDROID_PACKAGE=${identifier}
        export TAURI_ANDROID_PACKAGE_UNESCAPED=${identifier}
        export WRY_ANDROID_LIBRARY=${libName}
        export WRY_ANDROID_KOTLIN_FILES_OUT_DIR=$ANDROID_GEN/kotlin
        export TAURI_ANDROID_PROJECT_PATH=$ANDROID_GEN/project
      '';
    };
    deps = craneLib.buildDepsOnly (
      (
        if depsSrc == null
        then cargoArgs
        else
          removeAttrs cargoArgs ["src"]
          // {
            dummySrc = depsSrc;
            cargoVendorDir = vendorDir;
          }
      )
      // {
        postInstall = ''
          cp -r $ANDROID_GEN $out/android-gen
        '';
      }
    );
    vendorDir =
      if cargoVendorDir != null
      then cargoVendorDir
      else craneLib.vendorCargoDeps {inherit src;};
    # Starts from the glue the dependency build wrote, with its timestamps
    # (the store's), which are not newer than its build scripts' last run.
    restoreGlue = ''
      ${cargoArgs.preBuild}
      cp -r --preserve=timestamps ${deps}/android-gen/. $ANDROID_GEN/
      chmod -R u+w $ANDROID_GEN
    '';
    # The library crates compiled as the final build compiles them, with
    # the app's own crate a stub (libsSrc), so the final build compiles
    # only crm-chat-desktop.
    libs = craneLib.mkCargoDerivation (cargoArgs
      // {
        pname = "crm-chat-android-libs${variant}-${abi}";
        src = libsSrc;
        cargoArtifacts = deps;
        cargoVendorDir = vendorDir;
        preBuild = restoreGlue;
        buildPhaseCargoCommand = "cargoWithProfile build $cargoExtraArgs";
        installPhaseCommand = "mkdir -p $out";
      });
  in
    craneLib.mkCargoDerivation (
      cargoArgs
      // {
        cargoArtifacts =
          if libsSrc != null
          then libs
          else deps;
        src = libSrc;
        cargoVendorDir = vendorDir;
        preBuild = restoreGlue;
        doInstallCargoArtifacts = false;
        # Android binaries: the host's strip and patchelf must not touch them.
        dontFixup = true;
        buildPhaseCargoCommand = ''
          mkdir -p web/dist
          cp -a ${site}/. web/dist/
          cargo rustc --release $cargoExtraArgs --crate-type cdylib
        '';
        installPhaseCommand = ''
          gen=$ANDROID_GEN
          for file in kotlin/TauriActivity.kt kotlin/WryActivity.kt kotlin/proguard-wry.pro \
            project/app/proguard-tauri.pro project/app/tauri.build.gradle.kts \
            project/tauri.settings.gradle; do
            if [ ! -f "$gen/$file" ]; then
              echo "the Tauri build scripts did not write $file" >&2
              exit 1
            fi
          done
          mkdir -p $out/lib $out/kotlin $out/app
          ${ndkBin}/llvm-strip --strip-unneeded \
            target/${rustTarget}/release/lib${libName}.so -o $out/lib/lib${libName}.so
          cp $gen/kotlin/* $out/kotlin/
          cp $gen/project/app/proguard-tauri.pro $gen/project/app/tauri.build.gradle.kts $out/app/
          # tauri.settings.gradle points at Tauri's Android library in the
          # vendored crate sources. Gradle writes into a project's directory,
          # so keep a copy for the APK build to make writable.
          tauriAndroid=$(sed -n "s|^project(':tauri-android').projectDir = new File(\"\(.*\)\")$|\1|p" \
            $gen/project/tauri.settings.gradle)
          test -d "$tauriAndroid"
          cp -r "$tauriAndroid" $out/tauri-android
        '';
      }
    );
  rustLibs = lib.genAttrs abis (rustLibFor website);
  inspectLibs = lib.genAttrs abis (rustLibFor websiteInspect);
  # The Kotlin glue and Gradle snippets are the same for every ABI.
  glue = rustLibs.${lib.head abis};

  gradleJdk = gradle.override {java = jdk;};
  releaseTask = "assembleUniversalRelease";
  # The test build: debuggable, installed as <identifier>.test beside the
  # app, with WebView debugging on (MainActivity.kt) for the scenarios.
  debugTask = "assembleUniversalDebug";
  csv = f: lib.concatMapStringsSep "," f abis;
  # Runs in the build and in the mitm-cache update script, with the app's
  # library per ABI.
  preBuildWith = libs: ''
    export HOME=$NIX_BUILD_TOP/home
    export ANDROID_USER_HOME=$HOME/.android
    mkdir -p $ANDROID_USER_HOME

    generated=app/src/main/java/${packageDir}/generated
    mkdir -p $generated
    cp ${glue}/kotlin/* $generated/
    ${lib.concatMapStrings (abi: ''
        mkdir -p app/src/main/jniLibs/${abi}
        cp ${libs.${abi}}/lib/lib${libName}.so ${tdlibAndroid}/${abi}/libtdjson.so \
          app/src/main/jniLibs/${abi}/
      '')
      abis}
    cp ${glue}/app/proguard-tauri.pro ${glue}/app/tauri.build.gradle.kts app/
    cp -r ${glue}/tauri-android tauri-android
    chmod -R u+w app tauri-android
    cat > tauri.settings.gradle <<'EOF'
    include ':tauri-android'
    project(':tauri-android').projectDir = new File(settingsDir, 'tauri-android')
    EOF
    cat > app/tauri.properties <<'EOF'
    tauri.android.versionName=${version}
    tauri.android.versionCode=${toString versionCode}
    EOF
  '';

  # The APK as Gradle builds it, without the build's name.
  apk = stdenv.mkDerivation (finalAttrs: {
    pname = "crm-chat-android${variant}";
    inherit version;

    src = lib.fileset.toSource {
      root = ../desktop/gen/android;
      fileset = ../desktop/gen/android;
    };

    nativeBuildInputs = [gradleJdk];

    mitmCache = gradleJdk.fetchDeps {
      pkg = finalAttrs.finalPackage;
      data = lasting ./android-gradle-deps.json;
    };

    ANDROID_HOME = android.home;
    ANDROID_SDK_ROOT = android.home;

    gradleFlags =
      [
        "-Dorg.gradle.java.home=${jdk.home}"
        # Gradle's Maven aapt2 is a generic Linux binary; the SDK's runs here.
        "-Pandroid.aapt2FromMavenOverride=${aapt2Path}"
        "-Pandroid.builder.sdkDownload=false"
        "-Pkotlin.compiler.execution.strategy=in-process"
        "-PabiList=${csv (abi: abi)}"
        "-ParchList=${csv (abi: abiInfo.${abi}.arch)}"
        "-PtargetList=${csv (abi: abiInfo.${abi}.target)}"
      ]
      # The libraries come from rustLibs, not from the Tauri CLI.
      ++ lib.concatMap (profile:
        ["-x" "rustBuildUniversal${profile}"]
        ++ lib.concatMap (abi: ["-x" "rustBuild${capitalize abiInfo.${abi}.arch}${profile}"]) abis)
      ["Release" "Debug"];
    gradleBuildTask = releaseTask;
    # Record every download the real builds make (aapt2, lint, R8), not only
    # the declared configurations, for both APKs.
    gradleUpdateTask = "${releaseTask} ${debugTask}";

    preBuild = preBuildWith rustLibs;
    installPhase = ''
      runHook preInstall
      mkdir -p $out
      cp app/build/outputs/apk/universal/release/app-universal-release-unsigned.apk \
        $out/crm-chat-unsigned.apk
      runHook postInstall
    '';

    passthru = {
      inherit rustLibs identifier;
      testIdentifier = "${identifier}.test";
      debuggable = finalAttrs.finalPackage.overrideAttrs {
        pname = "crm-chat-android-test${variant}";
        preBuild = preBuildWith inspectLibs;
        gradleBuildTask = debugTask;
        installPhase = ''
          runHook preInstall
          mkdir -p $out
          cp app/build/outputs/apk/universal/debug/app-universal-debug.apk \
            $out/crm-chat-test.apk
          runHook postInstall
        '';
      };
      # The app itself, same identifier, but debuggable: signed with the same
      # key it installs over the app and keeps its data, and then `adb shell
      # run-as` reads that data. Only for the owner's own phone; put the
      # normal build back afterwards.
      inspectable = finalAttrs.finalPackage.overrideAttrs (old: {
        pname = "crm-chat-android-inspectable${variant}";
        preBuild = preBuildWith inspectLibs;
        gradleFlags = old.gradleFlags ++ ["-PcrmChatInspectable"];
      });
    };

    meta.sourceProvenance = with lib.sourceTypes; [
      fromSource
      binaryBytecode # Gradle dependencies from Maven
      binaryNativeCode # the Android SDK's build tools
    ];
  });

  # Adds assets/crm-chat-build.txt to an APK. It is unsigned, or re-signed
  # by android-sign, which aligns and signs it again.
  stamp = name: drv: file: attrs:
    runCommand name ({
        nativeBuildInputs = [zip];
        inherit buildStamp;
      }
      // attrs) ''
      mkdir -p $out assets
      cp ${drv}/${file} $out/${file}
      chmod u+w $out/${file}
      printf '%s\n' "$buildStamp" > assets/crm-chat-build.txt
      # A fixed time, so the same stamp gives the same APK.
      touch -d @315532800 assets/crm-chat-build.txt
      TZ=UTC zip -X -q $out/${file} assets/crm-chat-build.txt
    '';
in
  stamp "crm-chat-android${variant}-${version}" apk "crm-chat-unsigned.apk" {
    passthru = {
      inherit (apk) rustLibs identifier testIdentifier mitmCache;
      unstamped = apk;
      debuggable = stamp "crm-chat-android-test${variant}-${version}" apk.debuggable "crm-chat-test.apk" {};
      inspectable = stamp "crm-chat-android-inspectable${variant}-${version}" apk.inspectable "crm-chat-unsigned.apk" {};
    };
    inherit (apk) meta;
  }
