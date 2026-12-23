@needs:pinMessages
Feature: Pinned messages
  A message pinned in a chat shows as the chat's pinned message, for
  both sides.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: A pins and unpins a message
    Given B sends "pin me"
    When A pins "pin me"
    Then the chat with B shows the pinned message "pin me"
    And B sees "pin me" pinned
    When A unpins "pin me"
    Then the chat with B has no pinned message
    And B sees "pin me" not pinned

  Scenario: B pins a message
    Given A sends "B pins me" to the chat with B
    When B pins "B pins me"
    Then the chat with B shows the pinned message "B pins me" within 15 seconds

  @needs:manyPins
  Scenario: Several pinned messages, and all of them unpinned at once
    Given B sends "pinned first"
    And B sends "pinned second"
    When A pins "pinned first"
    And A pins "pinned second"
    Then the pinned messages of the chat with B are "pinned second, pinned first"
    When A unpins all messages in the chat with B
    Then the chat with B has no pinned message
    And B sees "pinned first" not pinned

  @needs:pinNotice
  Scenario: Pinning with a notification
    Given B sends "tell everyone"
    When A pins "tell everyone" and tells everyone
    Then the chat with B shows the pinned message "tell everyone"
    And B sees "tell everyone" pinned
