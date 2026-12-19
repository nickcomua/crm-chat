Feature: Emoji display and the emoji panel

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open

  Scenario: A lone emoji shows big, without a bubble, animated
    When B sends "👍"
    Then "👍" shows big, without a bubble
    And "👍" plays its animation

  Scenario: Emoji show as Apple's images, and load
    When B sends "fine 🎉"
    Then the emoji in "fine 🎉" is Apple's image
    And the emoji image has loaded

  Scenario: The composer shows a typed emoji as an image
    When A types "🙂" into the message field
    Then the message field shows "🙂" as an image

  Scenario: The panel's sections put an emoji in the composer and remember it
    When A picks "🇺🇦" from the panel's Flags section
    Then the message field shows "🇺🇦" as an image
    And the panel's Recent section lists "🇺🇦"

  @needs:formatting
  Scenario: A spoiler is veiled in the thread and in the chat list
    When B sends "a ||secret|| here"
    Then "secret" is veiled in "a secret here"
    And the chat with B's row veils "secret"

  @needs:customEmoji
  Scenario: A custom emoji shows from its sticker
    When B sends "a custom emoji: :test-custom-emoji:"
    Then the custom emoji in "a custom emoji: :test-custom-emoji:" shows its sticker
