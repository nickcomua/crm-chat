@needs:stickers
Feature: Stickers
  A sticker from a public pack arrives as one; A can add its pack, send
  from it, and remove it again.

  Background:
    Given A has a chat with B
    And A is online

  @needs:stickerPacks
  Scenario: Receiving a sticker, adding its pack, sending one, removing the pack
    When B sends a sticker from the pack "Test pack"
    Then A receives a sticker from B in the chat with B
    And B's last sticker belongs to the pack "Test pack"
    When A adds the sticker pack "Test pack"
    Then A's sticker packs include "Test pack"
    When A sends a sticker from the pack "Test pack" to the chat with B
    Then B receives a sticker from the pack "Test pack"
    When A removes the sticker pack "Test pack"
    Then A's sticker packs do not include "Test pack"

  Scenario: A sends a sticker of a pack A has
    When A sends the first sticker of A's own packs to the chat with B
    Then B receives a sticker

  # B sends the configured `:test-custom-emoji:` text (`customEmojiText`):
  # Telegram strips a custom emoji from what a non-Premium account sends.
  @needs:customEmoji @needs:customEmojiText
  Scenario: A custom emoji arrives as its sticker
    When B sends "a custom emoji: :test-custom-emoji:"
    Then "a custom emoji: :test-custom-emoji:" shows a custom emoji from the pack "Test pack"
