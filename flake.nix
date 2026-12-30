{
  description = "CRM Chat web shell and desktop shell";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

    crane.url = "https://flakehub.com/f/ipetkov/crane/0";

    fenix = {
      url = "https://flakehub.com/f/nix-community/fenix/0";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  # The nickcomua cache is Attic on alta; CI pushes what it builds there.
  # Machines on the awl mesh VPN reach it directly at alta.awl; the public
  # address is the fallback. Both have the same priority, and Nix keeps the
  # listed order between equal priorities. Off awl, Nix warns once per command
  # that alta.awl does not resolve and goes on without it. Both serve paths
  # signed with the key below, so the plain-HTTP address is still verified.
  nixConfig = {
    extra-substituters = [
      "https://cache.nixos.org"
      "https://nix-community.cachix.org"
      "http://alta.awl/nickcomua"
      "https://cache.kaminazuma.com/nickcomua"
    ];
    extra-trusted-public-keys = [
      "cache.nixos.org-1:6NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY="
      "nix-community.cachix.org-1:mB9FSh9qf2dCimDSUo8Zy7bkq5CX+/rkCWyvRCYg3Fs="
      "nickcomua:Jm9A/GR24HZdL8kAsbjZgki0f3+Kn/41oKp4YrWcQPQ="
    ];
  };

  outputs = {
    self,
    nixpkgs,
    crane,
    fenix,
  }: let
    systems = [
      "x86_64-linux"
      "aarch64-linux"
    ];
    perSystem = nixpkgs.lib.genAttrs systems (
      system: let
        pkgs = import nixpkgs {inherit system;};
        rustToolchain = fenix.packages.${system}.combine [
          (fenix.packages.${system}.latest.withComponents [
            "cargo"
            "clippy"
            "rust-src"
            "rustc"
            "rustfmt"
          ])
          fenix.packages.${system}.targets.wasm32-unknown-unknown.latest.rust-std
        ];
        # The one TLS and crypto library: the Rust networks link it (btls,
        # through BORING_BSSL_PATH) and so does TDLib.
        boringssl = pkgs.callPackage ./nix/boringssl.nix {};
        tdlib = pkgs.callPackage ./nix/tdlib.nix {inherit boringssl;};
        # VP9 with transparency, for video stickers (crates/stickers).
        libvpxVp9 = pkgs.callPackage ./nix/libvpx.nix {};
        # btls-sys links this build instead of compiling its own copy.
        boringEnv = {
          BORING_BSSL_PATH = "${boringssl}";
          BORING_BSSL_INCLUDE_PATH = "${boringssl}/include";
          CRM_CHAT_VPX_LIB = "${libvpxVp9}/lib";
          CRM_CHAT_VPX_INCLUDE = "${libvpxVp9}/include";
        };
        # The same for the scripts that run cargo themselves, with what
        # bindgen (btls-sys) needs: libclang and the C library's headers.
        boringShellEnv = ''
          export BORING_BSSL_PATH=${boringssl}
          export BORING_BSSL_INCLUDE_PATH=${boringssl}/include
          export CRM_CHAT_VPX_LIB=${libvpxVp9}/lib
          export CRM_CHAT_VPX_INCLUDE=${libvpxVp9}/include
          export LIBCLANG_PATH=${pkgs.llvmPackages.libclang.lib}/lib
          BINDGEN_EXTRA_CLANG_ARGS="$(< ${pkgs.stdenv.cc}/nix-support/libc-cflags) -isystem $(echo ${pkgs.llvmPackages.libclang.lib}/lib/clang/*/include)"
          export BINDGEN_EXTRA_CLANG_ARGS
        '';
        # The browser build: Emscripten, then OpenSSL and TDLib as static
        # libraries, merged into one archive that crates/telegram-web links.
        emscripten = pkgs.callPackage ./nix/emscripten.nix {};
        opensslWasm = pkgs.callPackage ./nix/openssl-wasm.nix {inherit emscripten;};
        tdlibWasm = pkgs.callPackage ./nix/tdlib-wasm.nix {
          inherit emscripten opensslWasm;
          tdlibSrc = tdlib.src;
          tdlibVersion = tdlib.version;
        };
        tdlibWasmArchive = pkgs.callPackage ./nix/tdlib-wasm-archive.nix {
          inherit emscripten tdlibWasm;
          tdlibSrc = tdlib.src;
        };
        # The Android app. The SDK is unfree and licence-gated, so it comes
        # from a second nixpkgs that accepts the licence and allows unfree
        # packages; nothing else is taken from it. The NDK and build tools
        # run on x86_64 hosts only; aarch64-linux gets `android` alone, built
        # with native stand-ins (androidArm below).
        androidPkgs = import nixpkgs {
          inherit system;
          config = {
            allowUnfree = true;
            android_sdk.accept_license = true;
          };
        };
        android = import ./nix/android-sdk.nix {inherit (androidPkgs) androidenv;};
        # arm64-v8a for phones; x86_64 for Waydroid and the emulator.
        androidAbis = ["arm64-v8a" "x86_64"];
        # BoringSSL for an Android ABI, with the NDK's compilers (`ndkBin`, or
        # their native stand-ins on aarch64): what btls-sys links and TDLib.
        androidRustTarget = {
          "arm64-v8a" = "aarch64-linux-android";
          "x86_64" = "x86_64-linux-android";
        };
        boringsslAndroidWith = ndkBin:
          pkgs.lib.genAttrs (builtins.attrValues androidRustTarget) (androidTarget:
            pkgs.callPackage ./nix/boringssl.nix {
              inherit androidTarget ndkBin;
              androidApi = android.minSdk;
            });
        boringsslAndroid = boringsslAndroidWith "${android.ndk}/toolchains/llvm/prebuilt/linux-x86_64/bin";
        libvpxAndroidWith = ndkBin:
          pkgs.lib.genAttrs (builtins.attrValues androidRustTarget) (androidTarget:
            pkgs.callPackage ./nix/libvpx.nix {
              inherit androidTarget ndkBin;
              androidApi = android.minSdk;
            });
        tdlibAndroidFor = abi:
          pkgs.callPackage ./nix/tdlib-android.nix {
            inherit android abi;
            androidTarget = androidRustTarget.${abi};
            boringsslAndroid = boringsslAndroid.${androidRustTarget.${abi}};
            tdlibSrc = tdlib.src;
            tdlibVersion = tdlib.version;
          };
        # libtdjson.so for every ABI, at <abi>/libtdjson.so: the layout
        # tdlib-rs reads through TDLIB_ANDROID_DIR and jniLibs uses.
        tdlibAndroid = pkgs.linkFarm "tdlib-android-${tdlib.version}" (map (abi: {
            name = "${abi}/libtdjson.so";
            path = "${tdlibAndroidFor abi}/lib/libtdjson.so";
          })
          androidAbis);
        # Its own toolchain, like the web build's, so adding the Android
        # target does not rebuild the desktop crates.
        rustToolchainAndroid = fenix.packages.${system}.combine [
          (fenix.packages.${system}.latest.withComponents ["cargo" "rustc" "rust-src"])
          fenix.packages.${system}.targets.aarch64-linux-android.latest.rust-std
          fenix.packages.${system}.targets.x86_64-linux-android.latest.rust-std
        ];
        craneLib = (crane.mkLib pkgs).overrideToolchain rustToolchain;
        nixSrc = pkgs.lib.fileset.toSource {
          root = ./.;
          fileset =
            pkgs.lib.fileset.difference
            (pkgs.lib.fileset.fileFilter (file: file.hasExt "nix") ./.)
            (pkgs.lib.fileset.maybeMissing ./web/repos);
        };
        cargoFiles = pkgs.lib.fileset.unions [
          (pkgs.lib.fileset.difference
            (craneLib.fileset.commonCargoSources ./.)
            (pkgs.lib.fileset.maybeMissing ./integration))
          ./integration/desktop/Cargo.toml
          ./integration/desktop/src
          ./integration/networks/Cargo.toml
          ./integration/networks/samples
          ./integration/networks/src
          ./integration/networks/tests
          ./third_party/tdlib-rs/tdlib-rs/tl
          # Non-Rust files the crates compile in (include_str!/include_bytes!).
          ./crates/webpush/tests/vectors.json
          ./crates/gmessages/src/check.js
          ./crates/mock-network/samples
          ./crates/mock-network/poses.json
          ./crates/slack/src/emoji.tsv
          ./crates/chrome-net/tests/fixtures
          ./crates/stickers/src/vp9.c
          ./crates/stickers/tests/samples
        ];
        src = pkgs.lib.fileset.toSource {
          root = ./.;
          fileset = cargoFiles;
        };
        # Each Rust chain's source: the real files of the crates it compiles
        # (`dirs`, plus `extra` files) over crane's dummy workspace, where
        # every other member is a stub made from its manifest alone. Cargo
        # still sees the whole workspace, but a change in a crate the chain
        # does not compile does not rebuild it. The dummy source and the
        # vendored dependencies are the dependency layers' own, so their
        # artifacts stay valid; naming cargoVendorDir also keeps crane from
        # reading Cargo.lock out of this derivation at evaluation time.
        dummySrc = craneLib.mkDummySrc {inherit src;};
        cargoVendorDir = craneLib.vendorCargoDeps {inherit src;};
        srcWith = name: dirs: extra: let
          real = pkgs.lib.fileset.toSource {
            root = ./.;
            fileset = pkgs.lib.fileset.unions (
              [./Cargo.toml ./Cargo.lock]
              ++ map (pkgs.lib.fileset.intersection cargoFiles) dirs
              ++ extra
            );
          };
        in
          # Named "source" like the full source, so every chain builds in
          # /build/source: cargo tells path crates apart by their path, and a
          # layer built elsewhere would not be reused (and binaries would
          # carry another path).
          pkgs.runCommand "source" {chain = name;} ''
            cp -r ${dummySrc} $out
            chmod -R u+w $out
            ${pkgs.lib.concatMapStrings (dir: ''
                rm -rf $out/${pkgs.lib.path.removePrefix ./. dir}
              '')
              dirs}
            cp -r ${real}/. $out/
            chmod -R u+w $out
          '';
        commonArgs =
          boringEnv
          // {
            inherit src;
            pname = "crm-chat";
            version = "0.1.0";
            strictDeps = true;
            nativeBuildInputs = [
              pkgs.pkg-config
              pkgs.perl
              pkgs.rustPlatform.bindgenHook
              tdlib
            ];
            buildInputs = [
              pkgs.webkitgtk_4_1
              pkgs.glib-networking
              pkgs.librsvg
              tdlib
            ];
          };
        # The crates.io and git dependencies in the release profile, for
        # clippy (`cargo check --all-targets`) and the desktop app. The build
        # step matches `cargo tauri build`'s (the app's package, with
        # tauri/custom-protocol), so the app does not rebuild tauri. No
        # `cargo test --release`: the tests run in the dev profile, from
        # cargoTestArtifacts.
        cargoArtifacts = craneLib.buildDepsOnly (commonArgs
          // {
            doCheck = false;
            cargoCheckExtraArgs = "--all-targets";
            cargoBuildExtraArgs = "-p crm-chat-desktop --features tauri/custom-protocol";
          });
        # cargoTests' commands without running them, in the same dev profile
        # (no --release), so cargoTests compiles only the workspace's crates.
        cargoTestArtifacts = craneLib.buildDepsOnly (commonArgs
          // {
            pname = "crm-chat-tests";
            CARGO_PROFILE = "";
            doCheck = false;
            buildPhaseCargoCommand = ''
              cargo test --no-run -p crm-chat-core -p crm-chat-telegram --locked
              cargo test --no-run -p tdlib-rs --no-default-features --features pkg-config --lib --locked
              cargo test --no-run -p crm-chat-integration-desktop --locked
              cargo build -p crm-chat-integration-desktop --locked
              cargo test --no-run -p crm-chat-network -p crm-chat-webpush -p crm-chat-chrome-net -p crm-chat-integration-networks --locked
              cargo test --no-run -p crm-chat-stickers -p crm-chat-share -p crm-chat-speech --locked
              cargo test --no-run -p crm-chat-account-kit -p crm-chat-gmessages -p crm-chat-gchat -p crm-chat-slack -p crm-chat-web-session -p crm-chat-linkedin -p crm-chat-x --features crm-chat-account-kit/testing --locked
            '';
          });
        # What the desktop app and the Android library compile: everything
        # but the browser client and the integration helper.
        appDirs = [
          ./desktop
          ./crates/core
          ./crates/telegram
          ./crates/whatsapp
          ./crates/discord
          ./crates/instagram
          ./crates/messenger
          ./crates/network
          ./crates/stickers
          ./crates/share
          ./crates/speech
          ./crates/tiktok
          ./crates/account-kit
          ./crates/gmessages
          ./crates/gchat
          ./crates/slack
          ./crates/web-session
          ./crates/linkedin
          ./crates/x
          ./crates/linkmedia
          ./crates/chrome-net
          ./third_party/tdlib-rs
        ];
        appFiles = [
          ./desktop/tauri.conf.json
          ./desktop/capabilities
          ./desktop/icons
        ];
        appSrc = srcWith "app" appDirs appFiles;
        # The app's library crates (tdlib-rs, core, telegram and the other
        # networks) with the app's own crate a stub: the source of the layers
        # between the dependencies and the desktop app or Android library.
        appLibsSrcOf = dirs: srcWith "app-libs" (pkgs.lib.remove ./desktop dirs) [];
        appLibsSrc = appLibsSrcOf appDirs;
        # Those crates compiled exactly as the desktop app compiles them (the
        # dependency layer's command, now with real sources), so the app's
        # build finds them fresh and compiles only crm-chat-desktop: a change
        # to the page no longer recompiles tdlib-rs and every network.
        cargoArtifactsApp = craneLib.mkCargoDerivation (commonArgs
          // {
            pname = "crm-chat-libs";
            src = appLibsSrc;
            inherit cargoArtifacts cargoVendorDir;
            doCheck = false;
            buildPhaseCargoCommand = ''
              cargoWithProfile build --locked -p crm-chat-desktop --features tauri/custom-protocol
            '';
            installPhaseCommand = "mkdir -p $out";
          });
        # clippy checks every member.
        clippySrc = pkgs.lib.fileset.toSource {
          root = ./.;
          fileset = pkgs.lib.fileset.unions [
            cargoFiles
            ./desktop/tauri.conf.json
            ./desktop/capabilities
            ./desktop/icons
            # Read by crm-chat-slack's tests.
            ./web/src/slackManifest.json
            # Read by crm-chat-core's tests.
            ./web/src/shownCases.json
            ./web/src/oneCases.json
            # Keeps what the browser build lacks out of Telegram's code.
            ./crates/telegram/clippy.toml
          ];
        };

        craneLibAndroid = (crane.mkLib pkgs).overrideToolchain rustToolchainAndroid;
        # `personal` turns on what no build given to anyone may have
        # (personalFeatures below).
        androidAppWith = {personal ? false}: let
          dirs = appDirs ++ pkgs.lib.optionals personal personalDirs;
        in
          pkgs.callPackage ./nix/android-app.nix ({
              craneLib = craneLibAndroid;
              gradle = pkgs.gradle_9;
              jdk = pkgs.jdk21;
              # The dependency layer's source; libSrc is what the library compiles.
              src = pkgs.lib.fileset.toSource {
                root = ./.;
                fileset = pkgs.lib.fileset.unions [
                  cargoFiles
                  ./desktop/tauri.conf.json
                  ./desktop/tauri.android.conf.json
                  ./desktop/capabilities
                  ./desktop/icons
                ];
              };
              libSrc = srcWith "android" dirs (appFiles ++ [./desktop/tauri.android.conf.json]);
              libsSrc = appLibsSrcOf dirs;
              inherit cargoVendorDir;
              # The page without the browser's wasm TDLib: the app calls the
              # Rust client through Tauri commands. Unstamped: the APK carries
              # the build's name (buildStamp). On aarch64 the website has no
              # wasm TDLib either, so it is the same build.
              website =
                if system == "x86_64-linux"
                then
                  websiteBuild.overrideAttrs {
                    pname = "crm-chat-website-app";
                    preBuild = "";
                  }
                else websiteBuild;
              inherit websiteInspect android;
              buildStamp = buildStamp + pkgs.lib.optionalString personal personalStamp;
            }
            // pkgs.lib.optionalAttrs personal {
              # Signal's `boring`, a dependency, compiles against this member.
              depsSrc = srcWith "android-personal-deps" [./crates/signal/boring-sys] [];
              features = personalFeatures;
              extraNativeBuildInputs = personalTools;
              variant = "-personal";
            }
            // (
              if system == "x86_64-linux"
              then {
                inherit tdlibAndroid boringsslAndroid;
                libvpxAndroid = libvpxAndroidWith "${android.ndk}/toolchains/llvm/prebuilt/linux-x86_64/bin";
                abis = androidAbis;
              }
              else androidArm
            ));
        androidApp = androidAppWith {};
        androidPersonal = androidAppWith {personal = true;};
        # A build its maker keeps to themselves, `.#android.personal` and
        # `.#desktop-personal`: with Signal, whose library is AGPL-3.0-only,
        # and speech recognised on the device, by a library and models under
        # GPL-3.0-or-later. Whoever gives such a build away has to put the whole
        # app under the AGPL (docs/plans/new-networks.md, voice-to-text.md). So
        # these are in no check, CI does not build them, .github/attic-push.sh
        # keeps anything named "personal" out of the public cache, and
        # checks.licence looks for both in the builds that are released.
        personalFeatures = ["agpl-signal" "gpl-speech"];
        personalDirs = [./crates/signal];
        # protoc, for the libraries' message definitions.
        personalTools = [pkgs.protobuf];
        personalStamp = " · personal build, not to be given away";
        # On aarch64, native compilers and an emulated aapt2 stand in for the
        # NDK's and SDK's x86_64 programs. TDLib is built here with them too, so
        # an APK does not wait for x86_64-linux's build in the binary cache.
        # Phones only, for now.
        androidArm = let
          tools = pkgs.callPackage ./nix/android-arm.nix {
            inherit android;
            glibcX86 = nixpkgs.legacyPackages.x86_64-linux.glibc;
            gccLibX86 = nixpkgs.legacyPackages.x86_64-linux.stdenv.cc.cc.lib;
          };
        in {
          abis = ["arm64-v8a"];
          ndkBin = tools.bin;
          boringsslAndroid = boringsslAndroidWith tools.bin;
          libvpxAndroid = libvpxAndroidWith tools.bin;
          tdlibAndroid = pkgs.linkFarm "tdlib-android-${tdlib.version}" [
            {
              name = "arm64-v8a/libtdjson.so";
              path = "${(tdlibAndroidFor "arm64-v8a").override {
                inherit (tools) ndk;
                cmakeBin = "${pkgs.cmake}/bin";
                boringsslAndroid = (boringsslAndroidWith tools.bin)."aarch64-linux-android";
              }}/lib/libtdjson.so";
            }
          ];
          aapt2Path = tools.aapt2;
        };

        # What the menu says this build is (web/src/build.ts): the version,
        # the commit (with "-dirty" for uncommitted changes) and its date.
        # Only the last, cheap steps carry it: stampSite, the desktop app's
        # wrapper and the APK's asset. So a commit that changes nothing else
        # rebuilds no site, app or Rust crate.
        buildStamp = let
          date = self.lastModifiedDate or "";
          day =
            if date == ""
            then ""
            else " · ${builtins.substring 0 4 date}-${builtins.substring 4 2 date}-${builtins.substring 6 2 date}";
        in "0.1.0 · ${self.shortRev or self.dirtyShortRev or "dev"}${day}";
        # A site build with its build.js naming this build.
        stampSite = name: site:
          pkgs.runCommand name {passthru.unstamped = site;} ''
            cp -r ${site} $out
            chmod u+w $out $out/build.js
            printf 'globalThis.crmChatBuild = %s\n' ${pkgs.lib.escapeShellArg (builtins.toJSON buildStamp)} > $out/build.js
          '';
        # The site, unstamped: what the apps embed and the checks build.
        websiteBuild = pkgs.buildNpmPackage {
          pname = "crm-chat-website";
          version = "0.1.0";
          src = pkgs.lib.fileset.toSource {
            root = ./web;
            fileset = pkgs.lib.fileset.unions [
              ./web/package.json
              ./web/package-lock.json
              ./web/index.html
              ./web/preview.html
              ./web/tsconfig.json
              ./web/vite.config.ts
              ./web/vitest.config.ts
              ./web/eslint.config.js
              ./web/.oxlintrc.json
              ./web/.oxlintrc.effect.json
              ./web/.oxfmtrc.json
              ./web/src
              ./web/public
            ];
          };
          npmDeps = pkgs.importNpmLock {npmRoot = ./web;};
          npmConfigHook = pkgs.importNpmLock.npmConfigHook;
          # cwebp: the build writes the emoji images as WebP (vite.config.ts).
          nativeBuildInputs = [pkgs.libwebp];
          npmFlags = [
            "--include=dev"
            "--legacy-peer-deps"
          ];
          preBuild = pkgs.lib.optionalString (system == "x86_64-linux") ''
            mkdir -p public/tdlib
            cp ${telegramWeb}/* public/tdlib/
          '';
          installPhase = ''
            runHook preInstall
            mkdir -p $out
            cp -r dist/. $out/
            runHook postInstall
          '';
        };
        website = stampSite "crm-chat-website-stamped-0.1.0" websiteBuild;
        # The page with Effect UI's inspector in it (web/src/entry.inspect.ts),
        # for the mock's app and the debuggable Android builds. Nothing that
        # is released has it: checks.inspector, and vite.config.ts itself.
        websiteInspect = websiteBuild.overrideAttrs {
          pname = "crm-chat-website-inspect";
          preBuild = "";
          CRM_CHAT_INSPECTOR = "1";
        };
        # The same site for GitHub Pages, which serves it under /crm-chat/.
        # The check workflow deploys it from main.
        websitePages = stampSite "crm-chat-website-pages-stamped-0.1.0" (websiteBuild.overrideAttrs {
          pname = "crm-chat-website-pages";
          CRM_CHAT_BASE = "/crm-chat/";
        });
        # Serves a site the way GitHub Pages does, for integration-test-login.
        pagesServe = pkgs.writeShellScript "crm-chat-pages-serve" ''
          exec ${pkgs.nodejs}/bin/node ${./integration/static-serve.mjs} "$1" "$2" /crm-chat/
        '';

        # The desktop app's binary. The wrapper and the build's name come
        # after it (desktop), so a new commit does not rebuild it. `features`
        # are the app's cargo features (the UI half's build adds
        # mock-network), `tools` what those need to build; `extraBins` are more
        # binaries of the workspace to build and install beside it.
        desktopBuildWith = {
          pname,
          src,
          features ? [],
          tools ? [],
          extraBins ? [],
          site ? websiteBuild,
        }:
          craneLib.mkCargoDerivation (
            commonArgs
            // {
              inherit pname src;
              version = "0.1.0";
              inherit cargoVendorDir;
              cargoArtifacts = cargoArtifactsApp;
              doInstallCargoArtifacts = false;
              nativeBuildInputs =
                commonArgs.nativeBuildInputs
                ++ [
                  pkgs.cargo-tauri
                  pkgs.jq
                  pkgs.patchelf
                ]
                ++ tools;
              buildPhaseCargoCommand = ''
                mkdir -p web/dist
                cp -a ${site}/. web/dist/
                jq 'del(.build.beforeBuildCommand)' desktop/tauri.conf.json > desktop/tauri.conf.json.new
                mv desktop/tauri.conf.json.new desktop/tauri.conf.json
                cargo tauri build --no-bundle ${pkgs.lib.optionalString (features != []) "--features ${pkgs.lib.concatStringsSep "," features}"}
                ${pkgs.lib.concatMapStrings (bin: ''
                    cargo build --release --locked -p ${bin} --bin ${bin}
                  '')
                  extraBins}
              '';
              installPhaseCommand = ''
                mkdir -p $out/bin
                install -Dm755 target/release/crm-chat-desktop $out/bin/.crm-chat-desktop-unwrapped
                ${pkgs.lib.concatMapStrings (bin: ''
                    install -Dm755 target/release/${bin} $out/bin/${bin}
                  '')
                  extraBins}
                patchelf --set-rpath "${
                  pkgs.lib.makeLibraryPath [
                    pkgs.webkitgtk_4_1
                    pkgs.gtk3
                    pkgs.glib
                    pkgs.cairo
                    pkgs.gdk-pixbuf
                    pkgs.pango
                    pkgs.dbus
                    pkgs.libsoup_3
                    pkgs.librsvg
                    tdlib
                    pkgs.zlib
                    # libstdc++: BoringSSL (btls-sys) is C++.
                    pkgs.stdenv.cc.cc.lib
                  ]
                }" $out/bin/.crm-chat-desktop-unwrapped
              '';
            }
          );
        desktopBuild = desktopBuildWith {
          pname = "crm-chat-unwrapped";
          src = appSrc;
        };
        # The app wrapped with what it needs at run time. `build` is a
        # desktopBuildWith; its other binaries are linked beside the app.
        # `stamp` is what the menu says it is.
        wrapDesktop = name: stamp: build:
          pkgs.runCommand name {
            nativeBuildInputs = [pkgs.makeWrapper];
            passthru.unwrapped = build;
          } ''
            mkdir -p $out/bin
            shopt -s dotglob nullglob
            for bin in ${build}/bin/*; do
              ln -s "$bin" $out/bin/
            done
            # WebKitGTK plays audio and video through GStreamer. Without its
            # plugins the web process crashes as soon as a chat shows a
            # player (no appsink or autoaudiosink); libav decodes H.264/AAC.
            # WebKitGTK 2.54's accelerated compositing crashed its web
            # process pushing video frames that are GL textures
            # (CoordinatedPlatformLayerBufferVideo) once a chat had many
            # videos and GIFs. So frames come in plain memory (no GL sink).
            # Not by turning compositing off (WEBKIT_DISABLE_COMPOSITING_MODE):
            # the player's thread then waits for the page to paint each frame,
            # and the page for that thread when it pauses or seeks a video,
            # which froze the whole app in a chat full of GIFs
            # (docs/plans/messaging-features.md, "Videos that leave the
            # page"). A default the user can override.
            # WebKit plays a file over HTTP with GStreamer's old playbin
            # unless told otherwise. That one stopped for good soon after
            # it started, in more than half the tries: a pause to buffer
            # that ends while the pause is still being made is never undone
            # (MediaPlayerPrivateGStreamer::updateStates). playbin3, which
            # it uses for everything else, plays on.
            # GStreamer keeps what it knows of its plugins in one file in the
            # user's cache, for every program. Where that is missing, or a
            # program with other plugins wrote it last, it loads them all
            # again, and WebKit has it do so on the page's own thread as the
            # first video shows: scrolling stood still for a third of a
            # second. So the file is made while the app starts. (In a
            # subshell of its own: the app has no child to wait for.)
            # WebKit types a picked file (File.type) by its name through
            # shared-mime-info's database on XDG_DATA_DIRS; without one (a
            # bare system, the build sandbox) every file is untyped and the
            # page sends a photo, a video or a GIF as a plain file.
            makeWrapper $out/bin/.crm-chat-desktop-unwrapped $out/bin/crm-chat-desktop \
              --set-default WEBKIT_GST_DISABLE_GL_SINK 1 \
              --set-default WEBKIT_GST_USE_PLAYBIN3 1 \
              --set CRM_CHAT_BUILD ${pkgs.lib.escapeShellArg stamp} \
              --prefix XDG_DATA_DIRS : "${pkgs.shared-mime-info}/share:${pkgs.gsettings-desktop-schemas}/share/gsettings-schemas/${pkgs.gsettings-desktop-schemas.name}:${pkgs.gtk3}/share/gsettings-schemas/${pkgs.gtk3.name}" \
              --prefix GIO_EXTRA_MODULES : "${pkgs.glib-networking}/lib/gio/modules" \
              --prefix GST_PLUGIN_SYSTEM_PATH_1_0 : "${
              pkgs.lib.makeSearchPathOutput "lib" "lib/gstreamer-1.0" (with pkgs.gst_all_1; [
                gstreamer
                gst-plugins-base
                gst-plugins-good
                gst-plugins-bad
                # Windows Media files (asfdemux), without its GPL plugins.
                (gst-plugins-ugly.override {enableGplPlugins = false;})
                gst-libav
              ])
            }" \
              --run '(${pkgs.coreutils}/bin/nice ${pkgs.lib.getExe' pkgs.gst_all_1.gstreamer "gst-inspect-1.0"} --exists identity </dev/null >/dev/null 2>&1 &)'
          '';
        desktop = wrapDesktop "crm-chat-0.1.0" buildStamp desktopBuild;
        desktopPersonal = wrapDesktop "crm-chat-personal-0.1.0" (buildStamp + personalStamp) (desktopBuildWith {
          pname = "crm-chat-personal-unwrapped";
          src = srcWith "app-personal" (appDirs ++ personalDirs) appFiles;
          features = personalFeatures;
          tools = personalTools;
        });
        # The UI half's app (docs/plans/network-contract.md, "The UI half"):
        # the desktop app with the mock network behind the trait (cargo
        # feature mock-network), and the mock's standalone host
        # (crm-chat-mock-network), which keeps the mock's world while the app
        # is closed. Test builds only.
        desktopMock = wrapDesktop "crm-chat-mock-0.1.0" buildStamp (desktopBuildWith {
          pname = "crm-chat-mock-unwrapped";
          src = srcWith "app-mock" (appDirs ++ [./crates/mock-network]) (appFiles ++ [./crates/mock-network/samples ./crates/mock-network/poses.json]);
          features = ["mock-network"];
          extraBins = ["crm-chat-mock-network"];
          site = websiteInspect;
        });

        wasm32 = craneLib.mkCargoDerivation (
          commonArgs
          // {
            pname = "crm-chat-core-wasm32";
            version = "0.1.0";
            src = srcWith "core" [./crates/core] [];
            inherit cargoVendorDir;
            doInstallCargoArtifacts = false;
            cargoArtifacts = craneLib.buildDepsOnly (
              commonArgs
              // {
                CARGO_BUILD_TARGET = "wasm32-unknown-unknown";
                cargoExtraArgs = "-p crm-chat-core";
              }
            );
            buildPhaseCargoCommand = ''
              cargo build -p crm-chat-core --locked --target wasm32-unknown-unknown
            '';
            installPhaseCommand = ''
              mkdir -p $out
              touch $out/checked
            '';
          }
        );
        # The web shell's Telegram client: crates/telegram-web on
        # wasm32-unknown-emscripten with TDLib linked in. Its own toolchain, so
        # adding the emscripten target does not rebuild the desktop crates.
        rustToolchainWeb = fenix.packages.${system}.combine [
          (fenix.packages.${system}.latest.withComponents ["cargo" "rustc" "rust-src"])
          fenix.packages.${system}.targets.wasm32-unknown-emscripten.latest.rust-std
        ];
        craneLibWeb = (crane.mkLib pkgs).overrideToolchain rustToolchainWeb;
        telegramWebArgs = {
          inherit src;
          pname = "crm-chat-telegram-web";
          version = "0.1.0";
          strictDeps = true;
          doCheck = false;
          cargoExtraArgs = "--locked -p crm-chat-telegram-web";
          CARGO_BUILD_TARGET = "wasm32-unknown-emscripten";
          # em++, not emcc: TDLib needs libc++. emcc runs wasm-bindgen after
          # the link (-sWASM_BINDGEN) and folds its API into the JS factory.
          CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_LINKER = "em++";
          CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_RUSTFLAGS = pkgs.lib.concatStringsSep " " [
            "-Crelocation-model=static"
            "-Clink-arg=-sWASM_BINDGEN"
            "-Clink-arg=-Wno-experimental"
            "-Clink-arg=-sMODULARIZE"
            "-Clink-arg=-sEXPORT_ES6"
            "-Clink-arg=-sALLOW_MEMORY_GROWTH=1"
            # Emscripten's default stack is 64 KiB; decoding TDLib's large
            # structs (serde) overflows it. STACK_OVERFLOW_CHECK turns an
            # overflow into an abort instead of silent memory corruption.
            "-Clink-arg=-sSTACK_SIZE=8MB"
            "-Clink-arg=-sSTACK_OVERFLOW_CHECK=1"
            "-Clink-arg=-sUSE_ZLIB=1"
            "-Clink-arg=-sWEBSOCKET_URL=wss://"
            # WasmFS with the patched socket support (nix/emscripten.nix).
            # TDLib's files live in OPFS; its operations suspend the module
            # through JSPI, entered only through `crm_run_suspendable`.
            "-Clink-arg=-sWASMFS"
            "-Clink-arg=-sJSPI"
            "-Clink-arg=-sJSPI_EXPORTS=crm_run_suspendable"
            "-Clink-arg=--pre-js=${./crates/telegram-web/pre.js}"
          ];
          TDLIB_WASM_DIR = tdlibWasmArchive;
          # The page downloads this module: optimise for size. rustc passes the
          # level on to emcc, whose wasm-opt pass then runs at -Os too.
          CARGO_PROFILE_RELEASE_OPT_LEVEL = "s";
          CARGO_PROFILE_RELEASE_LTO = "true";
          CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "1";
          nativeBuildInputs = [
            emscripten
            pkgs.wasm-bindgen-cli_0_2_129
          ];
          preConfigure = ''
            export HOME=$TMPDIR
          '';
        };
        telegramWeb = craneLibWeb.mkCargoDerivation (
          telegramWebArgs
          // {
            cargoArtifacts = craneLibWeb.buildDepsOnly telegramWebArgs;
            src = srcWith "telegram-web" [
              ./crates/core
              ./crates/telegram
              # crates/telegram implements the network contract.
              ./crates/network
              ./crates/share
              ./crates/stickers
              ./crates/telegram-web
              ./third_party/tdlib-rs
            ] [];
            inherit cargoVendorDir;
            doInstallCargoArtifacts = false;
            buildPhaseCargoCommand = ''
              cargo build --release --locked -p crm-chat-telegram-web
            '';
            installPhaseCommand = ''
              mkdir -p $out
              cp target/wasm32-unknown-emscripten/release/crm-chat-telegram-web.js $out/
              cp target/wasm32-unknown-emscripten/release/crm_chat_telegram_web.wasm $out/
            '';
          }
        );
        # The same crates, type-checked only: linking needs emcc and TDLib's
        # wasm, which are built on x86_64 alone. A machine without them still
        # hears of code that the browser cannot have (tokio's timers, once).
        telegramWebTypes = craneLibWeb.mkCargoDerivation (
          telegramWebArgs
          // {
            pname = "crm-chat-telegram-web-types";
            cargoArtifacts = null;
            inherit (telegramWeb) src;
            inherit cargoVendorDir;
            nativeBuildInputs = [];
            TDLIB_WASM_DIR = "${pkgs.emptyDirectory}";
            doInstallCargoArtifacts = false;
            buildPhaseCargoCommand = ''
              cargo check --locked -p crm-chat-telegram-web
            '';
            installPhaseCommand = "touch $out";
          }
        );
        # One cargo test builds both packages. coreTypes and telegramTests are
        # the same derivation so flake check does not compile the workspace twice.
        cargoTests = craneLib.mkCargoDerivation (
          commonArgs
          // {
            pname = "crm-chat-cargo-tests";
            version = "0.1.0";
            cargoArtifacts = cargoTestArtifacts;
            src =
              srcWith "tests" [
                ./crates/core
                ./crates/telegram
                ./integration/desktop
                ./third_party/tdlib-rs
                ./crates/network
                ./crates/chrome-net
                ./crates/account-kit
                ./crates/gmessages
                ./crates/gchat
                ./crates/slack
                ./crates/web-session
                ./crates/linkedin
                ./crates/x
                ./crates/webpush
                ./integration/networks
                # The networks the network half runs (its registry).
                ./crates/instagram
                ./crates/whatsapp
                ./crates/tiktok
                ./crates/discord
                ./crates/messenger
                # Stickers' conversion, and forwarding between two mocks.
                ./crates/stickers
                ./crates/share
                ./crates/mock-network
              ] [
                ./crates/mock-network/samples
                ./crates/mock-network/poses.json
                ./crates/stickers/src/vp9.c
                ./crates/stickers/tests/samples
                ./web/src/generated/core.ts
                # crm-chat-network's vocabulary test reads the page's list.
                ./web/src/networks.ts
                # What the page has people make their Slack app from.
                ./web/src/slackManifest.json
                # The cases of "is this chat shown", which the page reads too.
                ./web/src/shownCases.json
                ./web/src/oneCases.json
                # Web Push test vectors; the scenarios the harness binds.
                ./crates/webpush/tests/vectors.json
                ./crates/chrome-net/tests/fixtures
                ./scenarios
              ];
            inherit cargoVendorDir;
            doInstallCargoArtifacts = false;
            buildPhaseCargoCommand = ''
              export LD_LIBRARY_PATH=${tdlib}/lib:${pkgs.lib.makeLibraryPath [pkgs.zlib pkgs.stdenv.cc.cc.lib]}
              cargo test -p crm-chat-core -p crm-chat-telegram --locked
              cargo test -p tdlib-rs --no-default-features --features pkg-config --lib --locked
              # Offline half of the desktop integration test. Credentials and
              # saved accounts stay in the integration-test app (network, BWS).
              cargo test -p crm-chat-integration-desktop --locked
              cargo run -p crm-chat-integration-desktop --locked -- shape
              # The network contract, Web Push decryption (fixed vectors), and
              # the network half's offline part: every scenario step bound once.
              # The scenarios themselves run in integration-test-networks.
              # The TLS and HTTP/2 fingerprint against the Chromium capture.
              cargo test -p crm-chat-network -p crm-chat-webpush -p crm-chat-chrome-net -p crm-chat-integration-networks --locked
              # Stickers converted, and messages and stickers sent between two
              # mock networks.
              cargo test -p crm-chat-stickers -p crm-chat-share -p crm-chat-speech --locked
              # The account kit and the networks on it, each against a fake of its
              # service (Signal is not among them: docs/plans/new-networks.md).
              cargo test -p crm-chat-account-kit -p crm-chat-gmessages -p crm-chat-gchat -p crm-chat-slack -p crm-chat-web-session -p crm-chat-linkedin -p crm-chat-x --features crm-chat-account-kit/testing --locked
            '';
            installPhaseCommand = ''
              mkdir -p $out
              touch $out/checked
            '';
          }
        );
        integrationTest = pkgs.writeShellScript "crm-chat-integration-test" ''
          set -euo pipefail
          export PATH=${
            pkgs.lib.makeBinPath [
              rustToolchain
              pkgs.nodejs
              pkgs.pkg-config
              pkgs.gcc
            ]
          }:$PATH
          export CRM_CHAT_TDLIB=${tdlib}
          export PKG_CONFIG_PATH=${tdlib}/lib/pkgconfig:${pkgs.zlib.dev}/lib/pkgconfig
          export LD_LIBRARY_PATH=${tdlib}/lib:${pkgs.lib.makeLibraryPath [pkgs.zlib pkgs.stdenv.cc.cc.lib]}
          ${boringShellEnv}
          export CRM_CHAT_INVOCATION_DIR="$PWD"
          export CRM_CHAT_SECRETS=${./secretspec.toml}
          exec ${pkgs.bash}/bin/bash ${./integration/run.sh}
        '';
        # The network half (integration/networks): the shared scenarios
        # through the Network trait on saved test accounts, under
        # $CRM_CHAT_TEST_ACCOUNTS (default ~/.local/share/crm-chat-dev; layout
        # in integration/networks/src/config.rs). CRM_CHAT_NETWORKS=a,b picks
        # the networks (self-test: the trait crate's Everything). Not in flake
        # check: it needs the accounts and the networks themselves.
        integrationTestNetworks = pkgs.writeShellScript "crm-chat-integration-test-networks" ''
          set -euo pipefail
          export PATH=${
            pkgs.lib.makeBinPath [
              rustToolchain
              pkgs.pkg-config
              pkgs.gcc
              pkgs.curl
            ]
          }:$PATH
          export CRM_CHAT_TDLIB=${tdlib}
          export PKG_CONFIG_PATH=${tdlib}/lib/pkgconfig:${pkgs.zlib.dev}/lib/pkgconfig
          export LD_LIBRARY_PATH=${tdlib}/lib:${pkgs.lib.makeLibraryPath [pkgs.zlib pkgs.stdenv.cc.cc.lib]}
          ${boringShellEnv}
          cache=''${XDG_CACHE_HOME:-$HOME/.cache}/crm-chat
          export CRM_CHAT_SCENARIOS="''${CRM_CHAT_SCENARIOS:-$PWD/scenarios}"
          exec cargo run --release --locked --manifest-path "$PWD/Cargo.toml" \
            -p crm-chat-integration-networks --target-dir "$cache/integration-target" -- "$@"
        '';
        # The scenarios that run in both shells, with the driver they share
        # (integration/driver.mjs): the website in Chromium over the DevTools
        # Protocol, and the desktop app (.#desktop) in WebKitGTK through
        # WebKitWebDriver, in a private Xvfb display.
        scenarios = pkgs.lib.fileset.toSource {
          root = ./integration;
          fileset = pkgs.lib.fileset.fileFilter (file: file.hasExt "mjs") ./integration;
        };
        # The browser of the web shell: the machine's own Chromium, or the one
        # CHROMIUM names. It has to play H.264 and AAC, as people's browsers
        # do.
        chromiumEnv = ''
          export CHROMIUM=''${CHROMIUM:-$(command -v chromium || true)}
          if [ ! -x "$CHROMIUM" ]; then
            echo "chromium is not on PATH, and CHROMIUM names none" >&2
            exit 1
          fi
        '';
        # What both scenario apps need: the native helper (integration/
        # desktop), which approves QR logins and plays the peer account,
        # built the same way integration/run.sh does; both shells; and the
        # tools the scenarios call. `$1` names the app in messages.
        scenarioSetup = ''
          export PATH=${
            pkgs.lib.makeBinPath [
              pkgs.nodejs
              pkgs.zbar
              pkgs.ffmpeg
              rustToolchain
              pkgs.pkg-config
              pkgs.gcc
            ]
          }:$PATH
          export PKG_CONFIG_PATH=${tdlib}/lib/pkgconfig:${pkgs.zlib.dev}/lib/pkgconfig
          export LD_LIBRARY_PATH=${tdlib}/lib:${pkgs.lib.makeLibraryPath [pkgs.zlib pkgs.stdenv.cc.cc.lib]}
          ${boringShellEnv}
          cache=''${XDG_CACHE_HOME:-$HOME/.cache}/crm-chat
          cargo build --release --manifest-path "$PWD/integration/desktop/Cargo.toml" \
            --target-dir "$cache/integration-target"
          export CRM_CHAT_QR_APPROVER=$cache/integration-target/release/crm-chat-integration-desktop
          export CRM_CHAT_WEBSITE=${website}
          export CRM_CHAT_WEBSITE_SERVE=${vitePreview}
          export CRM_CHAT_SECRETS=${./secretspec.toml}
          export CRM_CHAT_DESKTOP_APP=${desktop}/bin/crm-chat-desktop
          export CRM_CHAT_WEBDRIVER=${pkgs.webkitgtk_4_1}/bin/WebKitWebDriver
          export CRM_CHAT_XVFB=${pkgs.xvfb}/bin/Xvfb
          export CRM_CHAT_PULSEAUDIO=${pkgs.pulseaudio}/bin/pulseaudio
          ${chromiumEnv}
          if ! command -v secretspec >/dev/null 2>&1; then
            echo "$1: secretspec is not on PATH" >&2
            exit 1
          fi
          if ! command -v bws >/dev/null 2>&1; then
            echo "$1: bws is not on PATH" >&2
            exit 1
          fi
          # CRM_CHAT_SHELLS picks the shells: web, desktop (both by default),
          # and android, which needs a device or Waydroid on adb.
          export CRM_CHAT_SHELLS=''${CRM_CHAT_SHELLS:-web desktop}
          for shell in $CRM_CHAT_SHELLS; do
            case $shell in
              web | desktop) ;;
              ${
            if system == "x86_64-linux"
            then ''
              android)
                # The test build, signed with this machine's key and
                # installed beside the app as its .test package.
                ${androidInstall} ${androidApp.debuggable}/crm-chat-test.apk
                export CRM_CHAT_ADB=${android.home}/platform-tools/adb
                export CRM_CHAT_ANDROID_PACKAGE=${androidApp.testIdentifier}
                ;;
            ''
            else ""
          }
              *)
                echo "$1: CRM_CHAT_SHELLS takes web, desktop and android, not $shell" >&2
                exit 2
                ;;
            esac
          done
        '';
        # QR login, chat list, history, scrolling back, reload and reopen
        # (integration/qr-login.mjs). The web shell runs on the website and on
        # the GitHub Pages build.
        integrationTestLogin = pkgs.writeShellScript "crm-chat-integration-test-login" ''
          set -euo pipefail
          set -- integration-test-login
          ${scenarioSetup}
          export CRM_CHAT_SHOTS_ROOT=$cache/shots/login
          exec secretspec run -f "$CRM_CHAT_SECRETS" --provider bws --scope app -- \
            ${pkgs.bash}/bin/bash -c ${pkgs.lib.escapeShellArg ''
            set -uo pipefail
            status=0
            run() {
              name=$1
              shift
              echo "integration-test-login: $name"
              if ! env "$@" CRM_CHAT_SHOTS="$CRM_CHAT_SHOTS_ROOT/$name" \
                ${pkgs.nodejs}/bin/node ${scenarios}/qr-login.mjs; then
                echo "integration-test-login: $name failed"
                status=1
              fi
            }
            for shell in $CRM_CHAT_SHELLS; do
              if [ "$shell" = web ]; then
                run web CRM_CHAT_SHELL=web
                run pages CRM_CHAT_SHELL=web CRM_CHAT_CHROMIUM_NAME=pages \
                  CRM_CHAT_WEBSITE=${websitePages} \
                  CRM_CHAT_WEBSITE_SERVE=${pagesServe} \
                  CRM_CHAT_WEBSITE_BASE=/crm-chat/
              else
                run "$shell" CRM_CHAT_SHELL="$shell"
              fi
            done
            exit "$status"
          ''}
        '';
        # Live messaging and media against Telegram with the two saved test
        # accounts: real-time text, receiving and sending every media kind,
        # the fullscreen viewer, round video playback and kept secret media
        # (integration/media.mjs).
        integrationTestMedia = pkgs.writeShellScript "crm-chat-integration-test-media" ''
          set -euo pipefail
          set -- integration-test-media
          ${scenarioSetup}
          export CRM_CHAT_SHOTS_ROOT=$cache/shots/media
          # The integration scope carries the test accounts' user ids; the
          # helper acts only on those two accounts.
          exec secretspec run -f "$CRM_CHAT_SECRETS" --provider bws --scope integration -- \
            ${pkgs.bash}/bin/bash -c ${pkgs.lib.escapeShellArg ''
            set -uo pipefail
            status=0
            for shell in $CRM_CHAT_SHELLS; do
              echo "integration-test-media: $shell"
              if ! CRM_CHAT_SHELL=$shell CRM_CHAT_SHOTS="$CRM_CHAT_SHOTS_ROOT/$shell" \
                ${pkgs.nodejs}/bin/node ${scenarios}/media.mjs; then
                echo "integration-test-media: $shell failed"
                status=1
              fi
            done
            exit "$status"
          ''}
        '';
        # Messaging features against real Telegram, in each shell: replies,
        # edits, deletes and their kept copies, reactions, forwarding,
        # selection, albums, search, pins and the Archive, sticker packs,
        # ghost mode, swipes and saving (integration/features.mjs).
        integrationTestFeatures = pkgs.writeShellScript "crm-chat-integration-test-features" ''
          set -euo pipefail
          set -- integration-test-features
          ${scenarioSetup}
          export CRM_CHAT_SHOTS_ROOT=$cache/shots/features
          exec secretspec run -f "$CRM_CHAT_SECRETS" --provider bws --scope integration -- \
            ${pkgs.bash}/bin/bash -c ${pkgs.lib.escapeShellArg ''
            set -uo pipefail
            status=0
            for shell in $CRM_CHAT_SHELLS; do
              echo "integration-test-features: $shell"
              if ! CRM_CHAT_SHELL=$shell CRM_CHAT_SHOTS="$CRM_CHAT_SHOTS_ROOT/$shell" \
                ${pkgs.nodejs}/bin/node ${scenarios}/features.mjs; then
                echo "integration-test-features: $shell failed"
                status=1
              fi
            done
            exit "$status"
          ''}
        '';
        # What the scenarios rely on in the browser shells
        # (integration/driver.test.mjs), on pages made for it; no network.
        integrationTestDriver = pkgs.writeShellScript "crm-chat-integration-test-driver" ''
          set -euo pipefail
          ${chromiumEnv}
          exec ${pkgs.nodejs}/bin/node --test ${scenarios}/driver.test.mjs
        '';
        # The UI half (integration/ui, docs/plans/network-contract.md, "The
        # UI half"): the shared scenarios and the UI-only suite on the
        # desktop app built with the mock network, B and the other actors
        # over the mock's control port. Only what the runner reads: its own
        # files, the driver, the scenarios, and the network half's bindings
        # (the runner checks the two halves bind the same sentences).
        uiRunner = pkgs.lib.fileset.toSource {
          root = ./.;
          fileset = pkgs.lib.fileset.unions [
            ./integration/driver.mjs
            ./integration/settings-pages.mjs
            ./integration/cdp.mjs
            ./integration/static-serve.mjs
            ./integration/ui
            ./scenarios
            ./integration/networks/src/steps/mod.rs
          ];
        };
        # What the runner needs to drive the desktop app headless.
        uiEnv = ''
          export PATH=${pkgs.lib.makeBinPath [pkgs.nodejs pkgs.coreutils]}:$PATH
          export CRM_CHAT_DESKTOP_APP=${desktopMock}/bin/crm-chat-desktop
          export CRM_CHAT_MOCK_HOST=${desktopMock}/bin/crm-chat-mock-network
          export CRM_CHAT_WEBDRIVER=${pkgs.webkitgtk_4_1}/bin/WebKitWebDriver
          export CRM_CHAT_XVFB=${pkgs.xvfb}/bin/Xvfb
          export CRM_CHAT_PULSEAUDIO=${pkgs.pulseaudio}/bin/pulseaudio
          export CRM_CHAT_FFMPEG=${pkgs.lib.getExe' pkgs.ffmpeg-headless "ffmpeg"}
          export CRM_CHAT_MESA=${pkgs.mesa}
        '';
        # `nix run .#integration-test-ui`: CRM_CHAT_SHELL picks the shell
        # (desktop by default; android with a device on adb, opt-in; web and
        # web-phone, the site in Chromium with the mock's app behind it; and
        # chrome-android, the same in Chrome on a phone), CRM_CHAT_UI_ONLY
        # some scenarios, CRM_CHAT_UI_JOBS how many run at once. Results and screenshots of failures go under
        # CRM_CHAT_UI_WORK (default ~/.cache/crm-chat/ui).
        integrationTestUi = pkgs.writeShellScript "crm-chat-integration-test-ui" ''
          set -euo pipefail
          ${uiEnv}
          export CRM_CHAT_SHELL=''${CRM_CHAT_SHELL:-desktop}
          export CRM_CHAT_WEBSITE=${websiteInspect}
          case $CRM_CHAT_SHELL in
            web | web-phone)
              ${chromiumEnv}
              ;;
          esac
          export CRM_CHAT_UI_WORK=''${CRM_CHAT_UI_WORK:-''${XDG_CACHE_HOME:-$HOME/.cache}/crm-chat/ui}
          mkdir -p "$CRM_CHAT_UI_WORK"
          exec ${pkgs.nodejs}/bin/node ${uiRunner}/integration/ui/run.mjs ${uiRunner}
        '';
        # `nix run .#perf-ui`: how fast the desktop app is with a heavy
        # account (integration/ui/perf.mjs, which names its settings).
        # CRM_CHAT_DESKTOP_APP and CRM_CHAT_MOCK_HOST may name another build,
        # and CRM_CHAT_MOCK_SITE another website, to compare.
        perfUi = pkgs.writeShellScript "crm-chat-perf-ui" ''
          set -euo pipefail
          app=''${CRM_CHAT_DESKTOP_APP:-} host=''${CRM_CHAT_MOCK_HOST:-}
          ${uiEnv}
          export CRM_CHAT_DESKTOP_APP=''${app:-$CRM_CHAT_DESKTOP_APP}
          export CRM_CHAT_MOCK_HOST=''${host:-$CRM_CHAT_MOCK_HOST}
          export CRM_CHAT_MOCK_SITE=''${CRM_CHAT_MOCK_SITE:-${websiteBuild}}
          exec ${pkgs.nodejs}/bin/node ${uiRunner}/integration/ui/perf.mjs
        '';
        loginTestAccount = pkgs.writeShellScript "crm-chat-login-test-account" ''
          set -euo pipefail
          export PATH=${
            pkgs.lib.makeBinPath [
              rustToolchain
              pkgs.pkg-config
              pkgs.gcc
              pkgs.coreutils
              pkgs.util-linux
            ]
          }:$PATH
          export CRM_CHAT_TDLIB=${tdlib}
          export PKG_CONFIG_PATH=${tdlib}/lib/pkgconfig:${pkgs.zlib.dev}/lib/pkgconfig
          export LD_LIBRARY_PATH=${tdlib}/lib:${pkgs.lib.makeLibraryPath [pkgs.zlib pkgs.stdenv.cc.cc.lib]}
          ${boringShellEnv}
          export CRM_CHAT_INVOCATION_DIR="$PWD"
          export CRM_CHAT_SECRETS=${./secretspec.toml}
          exec ${pkgs.bash}/bin/bash ${./integration/login.sh} "$@"
        '';
        webNodeModules = pkgs.importNpmLock.buildNodeModules {
          npmRoot = ./web;
          inherit (pkgs) nodejs;
        };
        # `vite preview` with web/vite.config.ts serves a website build. The
        # native loader imports the config in place, so this directory can
        # stay read-only.
        vitePreviewRoot = pkgs.runCommand "crm-chat-vite-preview" {} ''
          mkdir -p $out
          ln -s ${webNodeModules}/node_modules $out/node_modules
          cp ${./web/package.json} $out/package.json
          cp ${./web/vite.config.ts} $out/vite.config.ts
        '';
        vitePreview = pkgs.writeShellScript "crm-chat-vite-preview" ''
          set -euo pipefail
          if [ "$#" -ne 2 ]; then
            echo "usage: vite-preview ROOT PORT" >&2
            exit 1
          fi
          exec ${pkgs.nodejs}/bin/node ${vitePreviewRoot}/node_modules/vite/bin/vite.js \
            preview ${vitePreviewRoot} --configLoader native --outDir "$1" \
            --host 127.0.0.1 --port "$2" --strictPort
        '';
        websiteServe = pkgs.writeShellScript "crm-chat-website-serve" ''
          exec ${vitePreview} "''${1:-${website}}" "''${2:-4173}"
        '';
        # Signs the APK from .#android (or the APK given as $1, such as the
        # test build) and installs it with adb on the device adb picks
        # (ANDROID_SERIAL chooses one). The signing key is made on
        # first use and kept outside the repository: Android installs an
        # update only over an app signed with the same key, and anyone holding
        # the key can replace the app and read its Telegram session. Its
        # password is no protection; the file's permissions are.
        androidInstall = pkgs.writeShellScript "crm-chat-android-install" ''
          set -euo pipefail
          export PATH=${pkgs.lib.makeBinPath [pkgs.jdk21]}:$PATH
          dir=''${XDG_DATA_HOME:-$HOME/.local/share}/crm-chat
          keystore=$dir/android-signing.p12
          if [ ! -f "$keystore" ]; then
            mkdir -p "$dir"
            (umask 077 && keytool -genkeypair -keystore "$keystore" -storetype PKCS12 \
              -storepass crm-chat -alias crm-chat -keyalg RSA -keysize 4096 \
              -validity 10000 -dname "CN=crm-chat local build")
            echo "android-install: new signing key at $keystore; keep it to update the app"
          fi
          work=$(mktemp -d)
          trap 'rm -rf "$work"' EXIT
          ${androidSign} "$keystore" "''${1:-${androidApp}/crm-chat-unsigned.apk}" "$work/crm-chat.apk"
          ${android.home}/platform-tools/adb install -r --no-incremental "$work/crm-chat.apk"
        '';
        # Aligns and signs an APK with the key in a PKCS12 keystore (password
        # crm-chat, as android-install makes it), then prints the signing
        # certificate's digests. The release job signs .#android with it.
        androidSign = pkgs.writeShellScript "crm-chat-android-sign" ''
          set -euo pipefail
          if [ "$#" -ne 3 ]; then
            echo "usage: android-sign KEYSTORE UNSIGNED-APK SIGNED-APK" >&2
            exit 1
          fi
          export PATH=${pkgs.lib.makeBinPath [pkgs.jdk21]}:$PATH
          work=$(mktemp -d)
          trap 'rm -rf "$work"' EXIT
          ${android.buildTools}/zipalign -P 16 -f 4 "$2" "$work/aligned.apk"
          ${android.buildTools}/apksigner sign --ks "$1" --ks-pass pass:crm-chat \
            --out "$3" "$work/aligned.apk"
          ${android.buildTools}/apksigner verify --print-certs "$3"
        '';
        regenerateTdlibBindings = pkgs.writeShellScript "regenerate-tdlib-bindings" ''
          set -euo pipefail
          if [ ! -f third_party/tdlib-rs/tdlib-rs/tl/api.tl ]; then
            echo "regenerate-tdlib-bindings: run from the crm-chat repository" >&2
            exit 1
          fi
          cp ${tdlib.src}/td/generate/scheme/td_api.tl third_party/tdlib-rs/tdlib-rs/tl/api.tl
          echo "updated third_party/tdlib-rs/tdlib-rs/tl/api.tl from TDLib ${tdlib.version}"
        '';
        # tauri-build only checks that frontendDist exists. Clippy does not need
        # the website, which would pull the wasm TDLib build into this check.
        frontendStub = pkgs.writeTextDir "index.html" "<!doctype html><title></title>\n";
        # What every dev shell has (devShells below).
        devShellArgs = {
          npmDeps = webNodeModules;
          packages = [
            rustToolchain
            pkgs.nodejs
            pkgs.secretspec
            pkgs.cargo-tauri
            # A web view that reaches https, a display for it where there is
            # none, and a certificate for its tests' own servers:
            # desktop/examples/google-self-test.rs, `cargo test -- --ignored`.
            # xdotool is the person there.
            pkgs.xvfb-run
            pkgs.xdotool
            pkgs.openssl.bin
            # protoc: only the Signal feature (`agpl-signal`) builds with it.
            pkgs.protobuf
            pkgs.pkg-config
            pkgs.webkitgtk_4_1
            tdlib
            pkgs.rustPlatform.bindgenHook
            pkgs.importNpmLock.hooks.linkNodeModulesHook
            pkgs.mold
          ];
          # Links in the shell only, not in any package: the app's largest test
          # program takes 1.6 s with mold, 7 s with lld and 55 s with GNU ld
          # (aarch64, 300 MB).
          CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-Clink-arg=-fuse-ld=mold";
          CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-Clink-arg=-fuse-ld=mold";
          GIO_EXTRA_MODULES = "${pkgs.glib-networking}/lib/gio/modules";
          inherit (boringEnv) BORING_BSSL_PATH BORING_BSSL_INCLUDE_PATH CRM_CHAT_VPX_LIB CRM_CHAT_VPX_INCLUDE;
        };
        # The Vite dev server serves /tdlib/* from here; only the website
        # build copies the wasm into public/tdlib.
        withTelegramWeb = {CRM_CHAT_TELEGRAM_WEB = telegramWeb;};
      in {
        formatter = pkgs.alejandra;
        packages =
          {
            inherit website wasm32 tdlib;
            inherit desktop;
            desktop-mock = desktopMock;
            desktop-personal = desktopPersonal;
            website-pages = websitePages;
            default = desktop;
          }
          // pkgs.lib.optionalAttrs (system == "x86_64-linux") {
            inherit emscripten opensslWasm tdlibWasm tdlibWasmArchive telegramWeb;
            inherit tdlibAndroid;
            android-sdk = android.sdk;
            android = androidApp // {personal = androidPersonal;};
          }
          // pkgs.lib.optionalAttrs (system == "aarch64-linux") {
            android = androidApp // {personal = androidPersonal;};
          };
        checks = {
          nix-fmt =
            pkgs.runCommand "crm-chat-nix-fmt" {
              nativeBuildInputs = [pkgs.alejandra];
              src = nixSrc;
            } ''
              alejandra --check $src
              touch $out
            '';
          # The preview server swaps builds behind a symlink. Stub sites keep
          # this off the wasm build.
          website-serve =
            pkgs.runCommand "crm-chat-website-serve-test" {
              nativeBuildInputs = [pkgs.curl];
            } ''
              mkdir old new
              echo '<!doctype html>OLD' > old/index.html
              echo '<!doctype html>NEW' > new/index.html
              ln -s "$PWD/old" site
              ${vitePreview} "$PWD/site" 4173 > preview.log 2>&1 &
              for _ in $(seq 100); do
                curl -sf http://127.0.0.1:4173/ > /dev/null && break
                sleep 0.1
              done
              curl -sf http://127.0.0.1:4173/ | grep -q OLD
              ln -sfn "$PWD/new" site
              curl -sf http://127.0.0.1:4173/ | grep -q NEW
              kill %1
              touch $out
            '';
          nix-lint =
            pkgs.runCommand "crm-chat-nix-lint" {
              nativeBuildInputs = [pkgs.statix];
              src = nixSrc;
            } ''
              statix check $src
              touch $out
            '';
          # The page looks up what Rust says by its English text: a sentence
          # changed in Rust would show in English again without a word.
          rust-sentences = pkgs.runCommand "crm-chat-rust-sentences" {} ''
            cd ${pkgs.lib.fileset.toSource {
              root = ./.;
              fileset = pkgs.lib.fileset.unions [
                (pkgs.lib.fileset.fileFilter (file: file.hasExt "rs") ./crates)
                (pkgs.lib.fileset.fileFilter (file: file.hasExt "rs") ./desktop)
                ./scripts/rust-sentences.mjs
                ./web/src/languages/fromRust.uk.json
                ./web/src/languages/patterns.uk.json
              ];
            }}
            ${pkgs.nodejs}/bin/node scripts/rust-sentences.mjs
            touch $out
          '';
          # A helper of the Android activity that asks for a context too early
          # stops the app at every start; no other check starts it.
          android-early-context = pkgs.runCommand "crm-chat-android-early-context" {} ''
            cd ${pkgs.lib.fileset.toSource {
              root = ./.;
              fileset = pkgs.lib.fileset.unions [
                ./desktop/gen/android/app/src/main/java
                ./scripts/android-early-context.mjs
              ];
            }}
            ${pkgs.nodejs}/bin/node scripts/android-early-context.mjs
            touch $out
          '';
          # What the app writes to the phone's contacts, against Android's own
          # contacts provider, and the other Kotlin tests.
          android-tests = pkgs.callPackage ./nix/android-tests.nix {
            aapt2 =
              if system == "x86_64-linux"
              then "${android.buildTools}/aapt2"
              else androidArm.aapt2Path;
          };
          # The UI half's coverage alone: every step of every feature bound
          # once with its UI meaning, the shared set the network half's.
          integration-ui-coverage = pkgs.runCommand "crm-chat-integration-ui-coverage" {} ''
            ${pkgs.nodejs}/bin/node ${uiRunner}/integration/ui/coverage.mjs ${uiRunner}
            touch $out
          '';
          # The UI half on the desktop app with the mock network: fails on a
          # scenario that fails and is not in integration/ui/known-gaps.json,
          # and on a known gap that now passes.
          integration-ui = pkgs.runCommand "crm-chat-integration-ui" {} ''
            ${uiEnv}
            export HOME=$TMPDIR/home
            export XDG_RUNTIME_DIR=$TMPDIR/runtime
            export XDG_CONFIG_HOME=$TMPDIR/config
            export XDG_DATA_HOME=$TMPDIR/data
            export XDG_CACHE_HOME=$TMPDIR/cache
            mkdir -p "$HOME" "$XDG_RUNTIME_DIR" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME"
            chmod 700 "$XDG_RUNTIME_DIR"
            # The sandbox has no network, only loopback, where the mock is.
            # GLib's netlink monitor (WebKit's navigator.onLine) would say
            # offline, and the page "Waiting for network…" throughout; its
            # base monitor takes the network as there.
            export GIO_USE_NETWORK_MONITOR=base
            # Nor has it /etc/fonts, whose conf.d gives fontconfig the
            # generic families (sans-serif, serif, monospace). Without them
            # WebKit finds no font for the page's font-family list and takes
            # an empty last-resort face, of ascent and descent 0: text still
            # draws (each character falls back to DejaVu), but inline text,
            # such as a link in a message, is 0 px high and cannot be
            # clicked. This is a system's configuration.
            export FONTCONFIG_FILE=${pkgs.writeText "crm-chat-ui-fonts.conf" ''
              <?xml version="1.0"?>
              <!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
              <fontconfig>
                <include>${pkgs.fontconfig.out}/etc/fonts/conf.d</include>
                <dir>${pkgs.dejavu_fonts}/share/fonts</dir>
                <cachedir prefix="xdg">fontconfig</cachedir>
              </fontconfig>
            ''}
            # Nor /var/tmp, which every system has and nothing here may make.
            # WebKit keeps what it has loaded of a big video in a file there,
            # and without it the video never starts.
            mkdir -p "$TMPDIR/var-tmp"
            export NIX_REDIRECTS=/var/tmp=$TMPDIR/var-tmp
            export LD_PRELOAD=${pkgs.libredirect}/lib/libredirect.so
            export CRM_CHAT_SHELL=desktop
            export CRM_CHAT_UI_WORK=$TMPDIR/ui
            mkdir -p "$CRM_CHAT_UI_WORK"
            node ${uiRunner}/integration/ui/run.mjs ${uiRunner}
            touch $out
          '';
          inherit website wasm32 desktop;
          website-pages = websitePages;
          # The APK. The NDK and build tools exist for x86_64 hosts only.
          android =
            if system == "x86_64-linux"
            then androidApp
            else pkgs.runCommand "crm-chat-android-skipped" {} "touch $out";
          coreTypes = cargoTests;
          telegramTests = cargoTests;
          integrationOffline = cargoTests;
          integration-desktop-skip = pkgs.runCommand "crm-chat-integration-desktop-skip" {} ''
            CRM_CHAT_SECRET_GATE=env env -u TG_ID -u TG_HASH bash ${./integration/run.sh} >"$TMPDIR/skip.out"
            grep -q 'integration-test: skip (TG_ID and TG_HASH are absent)' "$TMPDIR/skip.out"
            if CRM_CHAT_SECRET_GATE=env env TG_ID=1 TG_HASH= bash ${./integration/run.sh} >"$TMPDIR/bad.out" 2>&1; then
              echo "malformed credentials should fail" >&2
              exit 1
            fi
            if grep -q 'integration-test: skip' "$TMPDIR/bad.out"; then
              echo "malformed credentials skipped" >&2
              exit 1
            fi
            touch $out
          '';
          # Same patched source for native, wasm and Android, and the vendored
          # scheme is that commit's td_api.tl. This builds no library.
          tdlib-pin =
            pkgs.runCommand "tdlib-pin" {
              nativeSrc = tdlib.src;
              wasmSrc = tdlibWasm.src;
              androidSrc = (tdlibAndroidFor "x86_64").src;
              bindings = ./third_party/tdlib-rs/tdlib-rs/tl/api.tl;
            } ''
              if [ "$nativeSrc" != "$wasmSrc" ]; then
                echo "native TDLib source $nativeSrc does not match wasm source $wasmSrc" >&2
                exit 1
              fi
              if [ "$nativeSrc" != "$androidSrc" ]; then
                echo "native TDLib source $nativeSrc does not match Android source $androidSrc" >&2
                exit 1
              fi
              # The source carries the Telegram-only network patch
              # (docs/plans/tdlib-network.md).
              grep -q 'crm-chat: no name resolution' "$nativeSrc/tdnet/td/net/GetHostByNameActor.cpp"
              cmp "$nativeSrc/td/generate/scheme/td_api.tl" "$bindings"
              touch $out
            '';
          telegramWeb =
            if system == "x86_64-linux"
            then
              pkgs.runCommand "telegram-web-check" {} ''
                js=${telegramWeb}/crm-chat-telegram-web.js
                wasm=${telegramWeb}/crm_chat_telegram_web.wasm
                test -s $js
                test -s $wasm
                od -An -tx1 -N4 $wasm | grep -q '00 61 73 6d'
                # The wasm-bindgen API, the JSPI entry point, OPFS sync access
                # handles and WebSocket-backed WasmFS sockets.
                grep -q crm_run_suspendable $js
                grep -q promising $js
                grep -q createSyncAccessHandle $js
                grep -q WebSocket $js
                ! grep -q IDBFS $js
                grep -q ' 6.0.13 ' ${tdlibWasm}/emscripten-version.txt
                touch $out
              ''
            else telegramWebTypes;
          # The patched WasmFS (nix/emscripten-wasmfs-sockets.patch): sockets
          # over WebSockets and blocking poll(), against a local echo server.
          emscripten-wasmfs =
            if system == "x86_64-linux"
            then
              pkgs.runCommand "emscripten-wasmfs-check" {
                nativeBuildInputs = [emscripten pkgs.nodejs];
              } ''
                export HOME=$TMPDIR
                cp ${./nix/tests/emscripten-wasmfs}/* .
                emcc sockets.c -o sockets.js -sWASMFS -sJSPI \
                  -sWEBSOCKET_URL=ws:// -sEXIT_RUNTIME
                node wsecho.mjs 8765 > server.log &
                server=$!
                for _ in $(seq 100); do
                  grep -q listening server.log && break
                  sleep 0.1
                done
                node sockets.js > actual.txt
                kill $server
                diff -u expected.txt actual.txt
                touch $out
              ''
            else pkgs.runCommand "emscripten-wasmfs-skipped" {} "touch $out";
          desktop-starts =
            pkgs.runCommand "crm-chat-desktop-starts" {
              nativeBuildInputs = [
                pkgs.xvfb-run
                pkgs.glibc
              ];
            } ''
              elf=${desktop}/bin/.crm-chat-desktop-unwrapped
              if ldd "$elf" | grep -q 'not found'; then
                echo "desktop binary is missing runtime libraries" >&2
                ldd "$elf" >&2
                exit 1
              fi
              export HOME=$TMPDIR/home
              export XDG_RUNTIME_DIR=$TMPDIR/runtime
              export XDG_CONFIG_HOME=$TMPDIR/config
              export XDG_DATA_HOME=$TMPDIR/data
              export XDG_CACHE_HOME=$TMPDIR/cache
              mkdir -p "$HOME" "$XDG_RUNTIME_DIR" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME"
              chmod 700 "$XDG_RUNTIME_DIR"
              set +e
              xvfb-run -a timeout 8s ${desktop}/bin/crm-chat-desktop >"$TMPDIR/desktop.log" 2>&1
              code=$?
              set -e
              if grep -q 'error while loading shared libraries' "$TMPDIR/desktop.log"; then
                cat "$TMPDIR/desktop.log" >&2
                exit 1
              fi
              if [ "$code" != 0 ] && [ "$code" != 124 ]; then
                echo "desktop exited $code" >&2
                cat "$TMPDIR/desktop.log" >&2
                exit 1
              fi
              touch $out
            '';
          clippy = craneLib.cargoClippy (
            commonArgs
            // {
              inherit cargoArtifacts;
              src = clippySrc;
              TAURI_CONFIG = builtins.toJSON {build.frontendDist = "${frontendStub}";};
              cargoClippyExtraArgs = "--all-targets -- --deny warnings";
            }
          );
          # The inspector reads the app's whole state and can send it any
          # message: only the test and debuggable builds may have it.
          inspector = pkgs.runCommand "crm-chat-inspector-test" {} ''
            has() { grep -rqE 'crmChatInspector|effect_ui_|ui-devtools' "$1"; }
            for site in ${websiteBuild} ${websitePages}; do
              if has "$site"; then
                echo "the inspector is in $site" >&2
                exit 1
              fi
            done
            if ! has ${websiteInspect}; then
              echo "the inspector is not in the build that should have it" >&2
              exit 1
            fi
            touch $out
          '';
          # Signal's library is AGPL-3.0-only: no build that is given to anyone
          # may contain it (personalFeatures above). The address its linking
          # code starts with is in every build that has it, and in no other.
          # TinyASR (crates/speech) is GPL-3.0-or-later: its models' address is
          # in the program only where the library is.
          licence = pkgs.runCommand "crm-chat-licence-test" {} ''
            for app in ${desktopBuild}/bin/.crm-chat-desktop-unwrapped ${
              pkgs.lib.optionalString (system == "x86_64-linux")
              (pkgs.lib.concatMapStringsSep " " (lib: "${lib}/lib/libcrm_chat_desktop_lib.so")
                (builtins.attrValues androidApp.rustLibs))
            }; do
              test -s "$app"
              if grep -qaF 'sgnl://linkdevice' "$app"; then
                echo "Signal's AGPL library is in $app" >&2
                exit 1
              fi
              if grep -qaF 'TelegramMessenger/TinyASR' "$app"; then
                echo "Telegram's GPL speech recogniser is in $app" >&2
                exit 1
              fi
            done
            touch $out
          '';
          typescript = websiteBuild.overrideAttrs {
            pname = "crm-chat-typescript";
            # Typecheck, lint, and vitest do not read the wasm binary. Drop the
            # website preBuild so this check does not wait on the wasm build.
            preBuild = "";
            buildPhase = ''
              npm run typecheck
              npm run lint
              npm run lint:eslint
              npm test
            '';
            installPhase = ''
              mkdir -p $out
              echo ok > $out/ok
            '';
          };
        };
        devShells = {
          # On aarch64 nothing else uses the browser's Telegram client, and
          # building it takes ~13 minutes after any Rust change, so `nix develop`
          # leaves it out there; `nix develop .#web` has it, for the dev server.
          default =
            pkgs.mkShell (devShellArgs
              // pkgs.lib.optionalAttrs (system == "x86_64-linux") withTelegramWeb);
          web = pkgs.mkShell (devShellArgs // withTelegramWeb);
          # `nix develop .#android`: the Tauri CLI's Android commands
          # (`cargo tauri android dev`, `init`) with the same SDK, NDK, Rust
          # target and TDLib as the Nix build. The CLI runs the project's Gradle
          # wrapper, which fetches from the network; the .#android package does
          # not.
          android = pkgs.mkShell {
            packages = [
              rustToolchainAndroid
              pkgs.cargo-tauri
              pkgs.nodejs
              pkgs.jdk21
            ];
            ANDROID_HOME = android.home;
            NDK_HOME = android.ndk;
            JAVA_HOME = pkgs.jdk21.home;
            TDLIB_ANDROID_DIR = tdlibAndroid;
          };
        };
        apps =
          pkgs.lib.optionalAttrs (system == "x86_64-linux") {
            android-install = {
              type = "app";
              program = "${androidInstall}";
            };
            android-sign = {
              type = "app";
              program = "${androidSign}";
            };
          }
          // {
            integration-test = {
              type = "app";
              program = "${integrationTest}";
            };
            integration-test-networks = {
              type = "app";
              program = "${integrationTestNetworks}";
            };
            integration-test-login = {
              type = "app";
              program = "${integrationTestLogin}";
            };
            integration-test-media = {
              type = "app";
              program = "${integrationTestMedia}";
            };
            integration-test-features = {
              type = "app";
              program = "${integrationTestFeatures}";
            };
            integration-test-driver = {
              type = "app";
              program = "${integrationTestDriver}";
            };
            integration-test-ui = {
              type = "app";
              program = "${integrationTestUi}";
            };
            perf-ui = {
              type = "app";
              program = "${perfUi}";
            };
            login-test-account = {
              type = "app";
              program = "${loginTestAccount}";
            };
            regenerate-tdlib-bindings = {
              type = "app";
              program = "${regenerateTdlibBindings}";
            };
            website-serve = {
              type = "app";
              program = "${websiteServe}";
            };
          };
      }
    );
  in {
    formatter = nixpkgs.lib.mapAttrs (_: v: v.formatter) perSystem;
    packages = nixpkgs.lib.mapAttrs (_: v: v.packages) perSystem;
    checks = nixpkgs.lib.mapAttrs (_: v: v.checks) perSystem;
    devShells = nixpkgs.lib.mapAttrs (system: v:
      {inherit (v.devShells) default web;}
      // nixpkgs.lib.optionalAttrs (system == "x86_64-linux") {inherit (v.devShells) android;})
    perSystem;
    apps = nixpkgs.lib.mapAttrs (_: v: v.apps) perSystem;
  };
}
