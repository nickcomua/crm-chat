# The Android SDK and NDK the Android app is built with. The SDK is unfree and
# licence-gated: flake.nix imports nixpkgs a second time, for this only, with
# the SDK licence accepted. Google ships the NDK and build tools for x86_64
# hosts only; nix/android-arm.nix stands in for them on aarch64-linux.
{androidenv}: let
  ndkVersion = "29.0.14206865";
  # The Android Gradle plugin's default (AGP 9.3); it looks for no other.
  buildToolsVersion = "36.0.0";
  # compileSdk and targetSdk in desktop/gen/android/app/build.gradle.kts.
  platformVersion = "37.0";
  # Tauri's own Android library (tauri/mobile/android) compiles against 36.
  tauriPlatformVersion = "36";
  # Google's CMake for NDK builds. nixpkgs' CMake drops /usr from the system
  # search prefixes, so it cannot find the NDK sysroot's libraries (zlib).
  cmakeVersion = "4.1.2";
  composition = androidenv.composeAndroidPackages {
    platformVersions = [tauriPlatformVersion platformVersion];
    buildToolsVersions = [buildToolsVersion];
    includeNDK = true;
    ndkVersions = [ndkVersion];
    includeCmake = true;
    cmakeVersions = [cmakeVersion];
    includeEmulator = false;
    includeSources = false;
    includeSystemImages = false;
  };
  sdk = composition.androidsdk;
  home = "${sdk}/libexec/android-sdk";
in {
  inherit sdk home ndkVersion buildToolsVersion platformVersion;
  # The NDK and CMake on their own, not through the composed SDK, so that
  # changing the SDK's platforms does not rebuild TDLib.
  ndk = "${composition.ndk-bundle}/libexec/android-sdk/ndk/${ndkVersion}";
  cmake = "${builtins.head composition.cmake}/libexec/android-sdk/cmake/${cmakeVersion}/bin";
  # zipalign and apksigner on their own, so that signing an APK (the release
  # job) does not download the whole SDK and NDK.
  buildTools = "${builtins.head composition.build-tools}/libexec/android-sdk/build-tools/${buildToolsVersion}";
  # The oldest Android the app runs on (Tauri's default, Android 7.0).
  minSdk = 24;
}
