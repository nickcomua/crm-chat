@needs:ghost @needs:readReceipts
Feature: Ghost mode and a read mark that failed
  Without a network for long a client gives a read mark up, and the page
  tells it once the account is connected again; not in ghost mode.

  Background:
    Given A has a chat with B
    And A is online
    And B sends "given up"
    And the chat with B shows 1 unread
    And A loses its network
    And A reads the chat with B
    And 20 seconds pass

  Scenario: A read mark that failed is told once A is connected again
    When A's network comes back
    Then B sees "given up" read within 30 seconds

  Scenario: Ghost mode turned on after it failed keeps it from B
    When A turns ghost mode on
    And A's network comes back
    Then A's connection reports ready within 30 seconds
    And B sees "given up" unread
