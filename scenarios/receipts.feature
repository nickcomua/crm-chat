Feature: Delivery and read marks on A's messages
  A's message shows how far it got: sending, sent (the network has it),
  delivered (B's device has it) and read (B has read it). Each step comes
  only after the one before, and only when it happened.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: A message is marked sent once the network has it
    When A sends "tick 1" to the chat with B
    Then "tick 1" is marked sent within 10 seconds

  @needs:readReceipts
  Scenario: A message is marked read once B reads it, not before
    When A sends "tick 2" to the chat with B
    Then "tick 2" is marked sent within 10 seconds
    And "tick 2" is not marked read
    When B reads the chat with A
    Then "tick 2" is marked read within 15 seconds
    And the preview of the chat with B is marked read

  @needs:deliveryReceipts @needs:readReceipts @needs:peerOffline
  Scenario: Sent, then delivered, then read
    Given B goes offline
    When A sends "tick 3" to the chat with B
    Then "tick 3" is marked sent within 10 seconds
    And "tick 3" is not marked delivered
    When B comes online
    Then "tick 3" is marked delivered within 30 seconds
    And "tick 3" is not marked read
    When B reads the chat with A
    Then "tick 3" is marked read within 15 seconds

  @needs:readReceipts
  Scenario: Reading marks every earlier message read too
    When A sends 3 numbered messages "batch" to the chat with B
    And B reads the chat with A
    Then "batch 1" is marked read within 15 seconds
    And "batch 3" is marked read

  @needs:readReceipts @needs:secondSession
  Scenario: A message sent on another device shows B's read here too
    When A elsewhere sends "tick 4" to the chat with B
    And B reads the chat with A
    Then "tick 4" is marked read within 15 seconds

  @needs:listened @needs:voice
  Scenario: A voice message A sends is marked played once B plays it
    When A sends a voice message to the chat with B
    Then A's last voice message is not marked played
    When B plays A's last voice message
    Then A's last voice message is marked played within 15 seconds

  @needs:listened @needs:voice
  Scenario: Playing B's voice message tells B
    Given B sends a voice message
    Then B sees B's last voice message not played
    When A plays B's last voice message
    Then B sees B's last voice message played within 15 seconds

  @needs:listened @needs:roundVideo
  Scenario: Watching B's round video message tells B
    Given B sends a round video message
    When A plays B's last round video message
    Then B sees B's last round video message played within 15 seconds
