Feature: A chat read without a network
  A read chat loses its number on this device at once, network or not. What
  the others and the network are told is another matter: a read mark once
  there is a network again, and nothing in ghost mode.

  Background:
    Given A has a chat with B
    And A is online
    And B sends "before the tunnel"
    And the chat with B shows 1 unread
    And A loses its network

  @needs:ghost @needs:readReceipts
  Scenario: The number goes at once and B is told later
    When A reads the chat with B
    Then the chat with B shows 0 unread within 5 seconds
    And B sees "before the tunnel" unread
    When A's network comes back
    Then B sees "before the tunnel" read within 30 seconds
    And the chat with B shows 0 unread

  @needs:ghost @needs:readReceipts
  Scenario: The number stays away when the read mark was given up
    When A reads the chat with B
    And 20 seconds pass
    Then the chat with B shows 0 unread
    When A turns ghost mode on
    And A's network comes back
    Then A's connection reports ready within 30 seconds
    And B sees "before the tunnel" unread
    And the chat with B shows 0 unread

  @needs:ghost @needs:readReceipts
  Scenario: Ghost mode turned on meanwhile tells nobody and the number stays away
    When A reads the chat with B
    And A turns ghost mode on
    And A's network comes back
    Then A's connection reports ready within 30 seconds
    And B sees "before the tunnel" unread
    And the chat with B shows 0 unread
    When B sends "after the tunnel"
    Then the chat with B shows 1 unread

  Scenario: Only what came since is counted
    When A reads the chat with B
    Then the chat with B shows 0 unread within 5 seconds
    When B sends "in the tunnel"
    And A's network comes back
    Then the chat with B shows 1 unread within 30 seconds

  @needs:readReceipts @needs:markUnread
  Scenario: A chat read without a network can be marked unread
    When A reads the chat with B
    And A marks the chat with B unread
    Then the chat with B is marked unread
    When A's network comes back
    Then B sees "before the tunnel" read within 30 seconds
    And the chat with B is marked unread within 10 seconds
