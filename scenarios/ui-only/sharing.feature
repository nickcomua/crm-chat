# Two networks in one app: the mock stands in for both, each with its own
# world and its own B (integration/ui/steps/sharing.mjs).
@shell:desktop
Feature: Messages and stickers go from one network to another

  Background:
    Given A has a chat with B
    And A also has a chat with B on another network

  @needs:forward
  Scenario: A message goes to chats of two networks at once
    Given A is online
    And B sends "for everyone"
    When A forwards "for everyone" to B on both networks
    Then B receives "for everyone" marked forwarded within 30 seconds
    And B receives "for everyone" on the other network within 30 seconds
    And A is told "Forwarded to 2 chats"

  @needs:forward
  Scenario: A photo with its caption goes to the other network, byte for byte
    Given A is online
    And B sends a photo with the caption "look at this"
    When A forwards "look at this" to B on the other network
    Then B receives the same photo on the other network within 30 seconds
    And B receives "look at this" on the other network

  @needs:forward
  Scenario: A chat that does not allow forwarding offers none
    Given the chat with B does not allow forwarding
    And A is online
    And B sends "stays here"
    Then the menu of "stays here" has no Forward

  @needs:stickers
  Scenario: A saved sticker outlives a restart and goes to the other network
    Given A is online
    And B sends a sticker from the pack "Test pack"
    When A saves the sticker B's last sticker
    And A restarts the app
    And A sends the saved sticker to B on the other network
    Then B receives a sticker on the other network within 30 seconds

  @needs:stickers
  Scenario: One network's pack is in the panel of the other
    Given A is online
    And B sends a sticker from the pack "Test pack"
    And A receives a sticker from B in the chat with B
    When A adds the sticker pack "Test pack"
    And A sends the first network's sticker of the pack "Test pack" to B on the other network
    Then B receives a sticker on the other network within 30 seconds
