Feature: Scheduled messages and sending options
  A scheduled message waits with the network, not in the chat and not at
  B, until its time or until A sends it now; A can move or delete it.

  Background:
    Given A has a chat with B
    And A is online

  @needs:scheduled
  Scenario: A scheduled message waits, then goes when sent now
    When A schedules "later 1" in the chat with B for 30 minutes from now
    Then "later 1" is scheduled in the chat with B for 29 to 31 minutes from now
    And the chat with B has 1 scheduled message
    And "later 1" is not in the chat with B
    And B does not have "later 1"
    When A sends the scheduled "later 1" now
    Then the chat with B has 0 scheduled messages
    And A sees "later 1" from A in the chat with B
    And B receives "later 1"

  @needs:scheduled
  Scenario: A scheduled message that went out while A was offline is read with the chat
    Given B sends "before it"
    And A sees "before it" from B in the chat with B
    And A schedules "went out" in the chat with B for 1 minutes from now
    And the chat with B has 1 scheduled message
    When A goes offline
    Then B receives "went out" within 120 seconds
    When A comes online
    And A sees "went out" from A in the chat with B
    And A reads the chat with B
    Then the chat with B shows 0 unread within 15 seconds

  @needs:scheduled
  Scenario: Moving a scheduled message a day later
    Given A schedules "later 2" in the chat with B for 30 minutes from now
    When A moves the scheduled "later 2" one day later
    Then "later 2" is scheduled in the chat with B for 1469 to 1471 minutes from now
    And the chat with B has 1 scheduled message
    When A deletes the scheduled "later 2"
    Then the chat with B has 0 scheduled messages

  @needs:scheduled
  Scenario: Deleting a scheduled message
    Given A schedules "never sent" in the chat with B for 30 minutes from now
    When A deletes the scheduled "never sent"
    Then the chat with B has 0 scheduled messages
    And B does not have "never sent"

  @needs:scheduled
  Scenario: Sending when B comes online
    Given B goes offline
    When A sends "when online" to the chat with B when B comes online
    Then "when online" is scheduled in the chat with B for when B comes online
    And B does not have "when online"
    When B comes online
    Then B receives "when online" within 30 seconds
