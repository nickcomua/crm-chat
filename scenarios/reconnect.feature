Feature: Connection and reconnecting
  The connection's state is reported as it changes. Lost, it comes back by
  itself; what B sent meanwhile arrives, and what A sent meanwhile goes
  out once, when it can.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: Coming online reports the connection until it is ready
    Given A goes offline
    When A comes online
    Then A's connection reports connecting within 5 seconds
    And A's connection reports ready within 30 seconds

  Scenario: A lost network is reported, and comes back by itself
    When A loses its network
    Then A's connection reports waiting for the network within 60 seconds
    When A's network comes back
    Then A's connection reports ready within 30 seconds

  Scenario: Messages B sent while A's network was lost arrive
    Given A reads the chat with B
    And A loses its network
    And B sends "while lost"
    When A's network comes back
    Then A sees "while lost" from B in the chat with B within 30 seconds
    And the chat with B shows 1 unread

  Scenario: A message A sent while the network was lost goes out once
    Given A loses its network
    When A sends "queued" to the chat with B
    Then "queued" is marked sending
    When A's network comes back
    Then "queued" is marked sent within 30 seconds
    And B has "queued" exactly once

  Scenario: A changed network connects again and brings messages live
    Given A has the chat with B open
    When A's network changes
    Then A's connection reports ready within 30 seconds
    When B sends "after the change"
    Then A sees "after the change" from B in the chat with B within 5 seconds

  Scenario: After a long time without network it still comes back
    Given A loses its network
    And 300 seconds pass
    When A's network comes back
    Then A's connection reports ready within 30 seconds
    When A sends "after a long time" to the chat with B
    Then "after a long time" is marked sent within 10 seconds
