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
