Feature: Unread counts
  A chat counts the messages from others that A has not read, here or on
  another device. The count rises with each one, falls when one is
  deleted, and clears when the chat is read anywhere.

  Background:
    Given A has a chat with B
    And A is online
    And A reads the chat with B

  Scenario: Each incoming message adds one
    When B sends "unread 1"
    Then the chat with B shows 1 unread within 10 seconds
    When B sends "unread 2"
    Then the chat with B shows 2 unread within 10 seconds

  Scenario: Many incoming messages are all counted
    When B sends 7 numbered messages "many"
    Then the chat with B shows 7 unread

  Scenario: Reading the chat here clears it
    Given B sends 2 numbered messages "here"
    And the chat with B shows 2 unread
    When A reads the chat with B
    Then the chat with B shows 0 unread within 5 seconds

  @needs:readReceipts
  Scenario: Reading the chat here tells B
    Given B sends "tell B"
    When A reads the chat with B
    Then B sees "tell B" read within 15 seconds

  Scenario: Reading the chat here stays read on the network
    Given B sends "stays read"
    When A reads the chat with B
    And A restarts the app
    Then the chat with B shows 0 unread
    When A's connection reports ready within 30 seconds
    Then the chat with B shows 0 unread

  @needs:secondSession
  Scenario: Reading the chat on another device clears it here
    Given B sends 2 numbered messages "elsewhere"
    And the chat with B shows 2 unread
    When A elsewhere reads the chat with B
    Then the chat with B shows 0 unread within 15 seconds

  @needs:secondSession
  Scenario: Reading the chat here clears it on another device
    Given B sends "read here"
    When A reads the chat with B
    Then A elsewhere sees the chat with B read within 60 seconds

  Scenario: A's own messages are never unread
    When A sends "mine" to the chat with B
    Then the chat with B shows 0 unread
    And the chat with B is not marked unread

  @needs:secondSession
  Scenario: A message A sends on another device leaves the chat read
    When A elsewhere sends "mine elsewhere" to the chat with B
    Then A sees "mine elsewhere" from A in the chat with B
    And the chat with B shows 0 unread

  Scenario: A message B sends while A has the chat open is read at once
    Given A has the chat with B open
    When B sends "while open"
    Then A sees "while open" from B in the chat with B within 5 seconds
    And the chat with B shows 0 unread

  @needs:readReceipts
  Scenario: A message B sends while A has the chat open is read for B too
    Given A has the chat with B open
    When B sends "open and read"
    Then B sees "open and read" read within 15 seconds

  @needs:delete
  Scenario: A deleted unread message is no longer counted
    Given B sends 2 numbered messages "gone"
    And the chat with B shows 2 unread
    When B deletes "gone 2"
    Then the chat with B shows 1 unread

  Scenario: A reaction is not an unread message
    Given A sends "react to me" to the chat with B
    When B reacts "👍" to "react to me"
    Then "react to me" shows the reaction "👍" from B
    And the chat with B shows 0 unread
