# The Android app's Kotlin tests, without a phone or an emulator: the tests in
# desktop/gen/android/app/src/test, and what the app writes to the phone's
# contacts (PhoneContactWriter.kt) against Android's own contacts provider with
# its real database, and what it puts on a notification (NoticeFaces.kt) with
# Android's own classes. nix/tests/contacts-provider/README.md says what is
# Android's there and what is not.
#
# Android's parts are Apache-2.0 and are not in the app: only this check has
# them.
{
  lib,
  runCommand,
  fetchurl,
  fetchzip,
  jdk21_headless,
  kotlin,
  dejavu_fonts,
  # The SDK's aapt2, for the provider's own resources.
  aapt2,
}: let
  jdk = jdk21_headless;
  # Each on its own, so that a change to a test does not rebuild the provider.
  jarList = lib.importJSON ./tests/contacts-provider/jars.json;
  manifest = ./tests/contacts-provider/AndroidManifest.xml;
  standIns = ./tests/contacts-provider/stand-ins;
  writerTest = ./tests/contacts-provider/PhoneContactWriterTest.kt;
  facesTest = ./tests/contacts-provider/NoticeFacesTest.kt;
  # Of the app only what the tests ask for: the rest needs Gradle's libraries.
  # A test of another class fails here until that class is in this list.
  app = lib.fileset.toSource {
    root = ../desktop/gen/android/app/src;
    fileset = lib.fileset.unions ([../desktop/gen/android/app/src/test/java]
      ++ map (name: ../desktop/gen/android/app/src/main/java/app/crmchat/android + "/${name}.kt") [
        "ChatFace"
        "ChatIds"
        "ContactRules"
        "NoticeFaces"
        "NoticePosts"
        "PartReader"
        "PhoneContactWriter"
        "PhotoAppRules"
        "ShareRules"
        "ShownTimes"
        "Words"
      ]);
  };

  # Robolectric (MIT) and Android 17 itself as Robolectric packs it, with
  # native code for x86_64 and aarch64 Linux: some 250 MB, the rest 35 MB.
  jars = lib.mapAttrsToList (url: hash: fetchurl {inherit url hash;}) jarList;
  isAndroid = jar: lib.hasPrefix "android-all-" jar.name;
  androidJar = lib.findFirst isAndroid null jars;
  libs = runCommand "android-test-libs" {nativeBuildInputs = [jdk];} (''
      mkdir -p $out
    ''
    + lib.concatMapStrings (jar:
      if lib.hasSuffix ".aar" jar.name
      then ''
        jar xf ${jar} classes.jar
        mv classes.jar $out/${lib.removeSuffix ".aar" jar.name}.jar
      ''
      else ''
        ln -s ${jar} $out/${jar.name}
      '') (lib.filter (jar: !isAndroid jar) jars));
  # The same as Google builds it (231 MB): to compile against, and for what
  # Robolectric itself loads. In the other one the constants are none any more,
  # and its classes run only inside Robolectric.
  plainAndroidJar = fetchurl {
    url = "https://repo1.maven.org/maven2/org/robolectric/android-all/17-robolectric-16653203/android-all-17-robolectric-16653203.jar";
    hash = "sha256-YPmDuL8YD6B5BZbCKhMMeezxi22ZG3Gd4jEA1Nb/YaE=";
  };
  # Where Robolectric looks for Android when it may not download it.
  androidDir = runCommand "android-test-sdk" {} ''
    mkdir $out
    ln -s ${androidJar} $out/${androidJar.name}
  '';

  # Android 17's release, the version of the jar above.
  aosp = path: hash:
    fetchzip {
      url = "https://android.googlesource.com/platform/${path}.tar.gz";
      inherit hash;
      stripRoot = false;
    };
  provider = aosp "packages/providers/ContactsProvider/+archive/3788ede92ad2ab5f69d7d5da740c1e449980949c" "sha256-Ym0PebQr0bp+1z62UdsjU2S5cdkJy0C/uuy9uKr9oxE=";
  common = aosp "frameworks/ex/+archive/4080c2d3e5a6387e0d064ce5744d56fc6a7c9bb7/common/java" "sha256-fcIvJUDbXAqyZ4peIPH4Z8pX4qkuQaymzSrm+yUpQrQ=";
  vcard = aosp "frameworks/opt/vcard/+archive/e33e498766f7860fb58fca9f2757123ec78c983e/java" "sha256-g/5YDM97ZIQyowIs1bcpDNfIyHiyAiOvFCc/pXpj7vk=";

  # The provider, compiled once: a change to the app does not come here.
  contactsProvider = runCommand "android-contacts-provider" {nativeBuildInputs = [jdk];} ''
    cp -r --no-preserve=mode ${provider}/src src
    contacts=src/com/android/providers/contacts

    # The two questions to the system answered here (README.md).
    substituteInPlace $contacts/ContactDirectoryManager.java --replace-fail \
      'return pm.queryContentProviders(null, 0, 0, CONTACT_DIRECTORY_META_DATA);' \
      'return new java.util.ArrayList<>();'
    substituteInPlace $contacts/util/UserUtils.java --replace-fail \
      'return userProperties.getUseParentsContacts();' 'return false;' --replace-fail \
      'final UserProperties userProperties = userManager.getUserProperties(' \
      'java.util.Objects.requireNonNull('

    # What Android's own build generates: its switches, and its counters.
    write() {
      local package=$1
      mkdir -p "gen/''${package//.//}"
      cat > "gen/''${package//.//}/$2.java"
    }
    flags() {
      local package=$1
      shift
      {
        echo "package $package; public final class Flags {"
        for name in "$@"; do
          echo "public static boolean $name() { return Boolean.getBoolean(\"switch.$name\"); }"
        done
        echo '}'
      } | write "$package" Flags
    }
    flags com.android.providers.contacts.flags \
      $(sed -nE 's/^ *name: *"([a-z0-9_]+)".*/\1/p' ${provider}/contactsprovider_flags.aconfig | sed -E 's/_([a-z0-9])/\U\1/g')
    flags android.content.pm stayStopped
    flags android.provider newAccountAttributesApiEnabled
    flags android.app.privatecompute.flags enablePccFrameworkSupport
    {
      echo 'package com.android.providers.contacts.util; public class ContactsProviderStatsLog {'
      grep -rhoE 'CONTACTS_PROVIDER_[A-Z_0-9]+' src | sort -u | awk '{ print "public static final int " $1 " = " NR ";" }'
      echo 'public static void write(Object... said) {} }'
    } | write com.android.providers.contacts.util ContactsProviderStatsLog
    echo 'package com.android.providers.contacts; public final class EventLogTags {
      public static void writeContactsUpgradeReceiver(Object... said) {} }' \
      | write com.android.providers.contacts EventLogTags

    mkdir -p res $out/classes
    cp -r ${provider}/res/{layout,values} res/
    ${aapt2} compile --dir res -o res.zip
    ${aapt2} link -I ${plainAndroidJar} --manifest ${manifest} \
      --java gen --auto-add-overlay -o $out/provider.apk res.zip

    javac -nowarn -proc:none --release 17 -d $out/classes \
      -cp "${plainAndroidJar}:${libs}/*" \
      $(find src gen ${common} ${vcard} ${standIns} -name '*.java')
  '';
in
  runCommand "crm-chat-android-tests" {
    nativeBuildInputs = [jdk kotlin];
    passthru = {inherit contactsProvider;};
  } ''
    export HOME=$TMPDIR JAVA_HOME=${jdk}
    libs=$(echo ${libs}/*.jar | tr ' ' :)

    kotlinc -nowarn -jvm-target 17 -include-runtime -d tests.jar \
      -cp "${contactsProvider}/classes:${plainAndroidJar}:$libs" \
      $(find ${app} -name '*.kt') ${writerTest} ${facesTest}

    mkdir -p config/com/android/tools
    cat > config/com/android/tools/test_config.properties <<EOF
    android_resource_apk=${contactsProvider}/provider.apk
    android_merged_manifest=${manifest}
    android_custom_package=com.android.providers.contacts
    EOF

    # A font to draw letters with: Robolectric's own are in a jar of 200 MB.
    mkdir config/fonts
    cp ${dejavu_fonts.minimal}/share/fonts/truetype/DejaVuSans.ttf config/fonts/
    cat > config/fonts/fonts.xml <<EOF
    <familyset><family name="sans-serif">
    <font weight="400" style="normal">DejaVuSans.ttf</font>
    </family></familyset>
    EOF

    # Every test there is, so that a new one is not left out.
    names=$(cd ${app}/test/java; find . -name '*Test.kt' | sed 's|^\./||; s|\.kt$||' | tr / .)
    opens=$(for package in lang util io net nio; do echo "--add-opens=java.base/java.$package=ALL-UNNAMED"; done)
    java -Xmx2g $opens \
      -Drobolectric.offline=true -Drobolectric.dependency.dir=${androidDir} \
      ${lib.concatMapStringsSep " " (name: "-Dswitch.${name}=true") [
      # On in the phone's later version of the provider.
      "enforceStrictSqlChecks"
      "restrictPiiDataUriColumns"
      "enableNewDefaultAccountRuleFlag"
      "enableDynamicEligibleDefaultAccount"
      "cp2SyncSearchIndexFlag"
    ]} \
      -cp "config:tests.jar:${contactsProvider}/classes:$libs:${plainAndroidJar}" \
      org.junit.runner.JUnitCore $names \
      app.crmchat.android.PhoneContactWriterTest app.crmchat.android.NoticeFacesTest | tee result
    grep -q '^OK (' result
    touch $out
  ''
