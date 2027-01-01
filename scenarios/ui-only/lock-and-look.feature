Feature: The app's own lock, look and files
  A PIN over the app, how it looks, what loads by itself, and a chat saved
  to files. These are this device's own, for every network, so they run on
  the page only.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: The PIN shuts the app at the start and by hand
    Given A locks the app with the PIN "2468"
    When A locks the app now
    Then the app is locked, and no chat can be seen or read
    When A enters the PIN "1111"
    Then the lock says "That is not the PIN."
    When A enters the PIN "2468"
    Then the app is open
    When A reloads the locked page
    Then the app is locked, and no chat can be seen or read

  # On a phone Settings, where the app is locked by hand, takes the chat's place.
  @needs:wideScreen
  Scenario: What comes while the app is locked is not read until it opens
    Given A has the chat with B open
    And A locks the app with the PIN "2468"
    And A locks the app now
    When B sends "Are you there?"
    Then B sees "Are you there?" unread
    And the app is locked, and no chat can be seen or read
    When A enters the PIN "2468"
    Then the app is open
    And B sees "Are you there?" read

  Scenario: While the app is locked a notification names nobody
    Given A locks the app with the PIN "2468"
    When B sends "before the lock"
    Then the desktop shows "before the lock" from the chat with B
    And that notification has a picture
    When A locks the app now
    Then the desktop says that 1 message came, and not from whom
    And that notification has no picture
    When B sends "Are you there?"
    Then the desktop says that 1 message came, and not from whom
    And that notification has no picture
    When A enters the PIN "2468"
    Then the app is open
    When B sends "after the lock"
    Then the desktop shows "after the lock" from the chat with B

  @needs:wideScreen
  Scenario: A locked app tells of the chat that is open behind the lock
    Given A has the chat with B open
    And A locks the app with the PIN "2468"
    And A locks the app now
    When B sends "Are you there?"
    Then the desktop says that 1 message came, and not from whom

  Scenario: Names in notifications while locked, for who wants them
    Given A locks the app with the PIN "2468"
    And A lets notifications show names while the app is locked
    And A locks the app now
    When B sends "Are you there?"
    Then the desktop shows "Are you there?" from the chat with B

  Scenario: A forgotten PIN loses nothing
    Given A locks the app with the PIN "2468"
    And A locks the app now
    When A opens the app with the recovery code
    Then the app is open
    And the app has no lock
    And the chat with B is in the list once

  Scenario: The PIN is not kept as it is
    Given A locks the app with the PIN "2468"
    Then the page's storage does not hold "2468"

  Scenario: Text size, colours and a background
    Given B sends "How large is this?"
    And A has the chat with B open
    When A sets "Text size" to "Largest"
    And A sets "Colours" to "Forest"
    And A sets "Background" to "Sand"
    # On a phone Settings took its place.
    And A has the chat with B open
    Then the text of B's last message is 26 pixels large
    When A reloads the page
    And A has the chat with B open
    Then the text of B's last message is 26 pixels large

  Scenario: A style is put on at once and kept
    Given B sends "How does this look?"
    And A has the chat with B open
    When A chooses the style "Terminal"
    # On a phone Settings took its place.
    And A has the chat with B open
    Then the app is drawn in the style "terminal"
    And the chats, the thread and its letters are the style's
    When A starts the app twice
    Then the app is drawn in the style "terminal"
    When A chooses the style "Usual"
    Then the app is drawn in the style "usual"

  Scenario: Each style's sample looks like that style, whichever is on
    Then each style's sample looks the same under every style, in that style's letters
    When A sets "Colours" to "Forest"
    And A sets "Night mode" to "At night"
    And A sets night to last all day
    Then the page is dark
    And each style's sample looks the same under every style, in that style's letters

  Scenario: The styles are chosen with the keyboard
    When A goes to the next style with the arrow key
    Then the app is drawn in the style "gallery"
    When A reloads the page
    Then the app is drawn in the style "gallery"

  Scenario: Every style has its night
    When A chooses the style "Broadsheet"
    And A sets "Night mode" to "At night"
    And A sets night to last all day
    Then the page is dark
    And the app is drawn in the style "broadsheet"
    When A reloads the page
    Then the page is dark
    And the app is drawn in the style "broadsheet"

  Scenario: The app speaks another language, and English again
    When A chooses the app's language "Українська"
    Then Settings has the parts "Вигляд" and "Блокування програми"
    When A reloads the page
    Then Settings has the parts "Вигляд" and "Блокування програми"
    When A chooses the app's language "English"
    Then Settings has the parts "Appearance" and "App lock"

  Scenario: Night by the clock
    When A sets "Night mode" to "At night"
    And A sets night to last all day
    Then the page is dark
    When A sets "Night mode" to "By hand"
    Then the page is dark

  @needs:chatThemes
  Scenario: A chat's theme is the network's
    Given A has the chat with B open
    When A gives the chat with B the theme "🌿"
    Then the chat with B is drawn in its own colours
    When A gives the chat with B the theme "Usual"
    Then the chat with B is drawn in the usual colours

  @needs:photos
  Scenario: Photos wait for a tap when A says so
    Given A sets "Load photos by themselves" to "Never"
    And A has the chat with B open
    When B sends a photo
    Then B's last photo waits for a tap

  @shell:desktop @needs:photos
  Scenario: A chat is saved to files
    Given B sends "Keep this one"
    And B sends a photo
    And A has the chat with B open
    When A saves the chat with B to files
    Then the saved folder has "Keep this one" and 1 file
    And the saved folder names no other chat
