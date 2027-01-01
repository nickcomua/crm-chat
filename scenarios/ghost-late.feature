@needs:ghost @needs:readReceipts
Feature: Ghost mode while a read mark waits
  A chat read without a network is told once the network is back. Ghost
  mode turned on meanwhile holds for that read mark too, whichever switch
  it is: Settings, the person's or the chat's own. Off for the person, they
  are told all the same.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: A chat read without a network is told once it is back
    Given B sends "read while lost"
    And the chat with B shows 1 unread
    And A loses its network
    When A reads the chat with B
    And A's network comes back
    Then B sees "read while lost" read within 60 seconds

  Scenario: Ghost mode turned on before the network is back keeps it from B
    Given B sends "ghost while lost"
    And the chat with B shows 1 unread
    And A loses its network
    When A reads the chat with B
    And A turns ghost mode on
    And A's network comes back
    Then A's connection reports ready within 60 seconds
    And B sees "ghost while lost" unread

  Scenario: Ghost mode turned on for the person before the network is back keeps it from them
    Given B sends "always while lost"
    And the chat with B shows 1 unread
    And A loses its network
    When A reads the chat with B
    And A always uses ghost mode with B
    And A's network comes back
    Then A's connection reports ready within 60 seconds
    And B sees "always while lost" unread

  Scenario: Ghost mode turned on in the chat before the network is back keeps it from B
    Given B sends "here while lost"
    And the chat with B shows 1 unread
    And A loses its network
    When A reads the chat with B
    And A turns ghost mode on in the chat with B
    And A's network comes back
    Then A's connection reports ready within 60 seconds
    And B sees "here while lost" unread

  Scenario: A person ghost mode is never on with is told all the same
    Given A never uses ghost mode with B
    And B sends "never while lost"
    And the chat with B shows 1 unread
    And A loses its network
    When A reads the chat with B
    And A turns ghost mode on
    And A's network comes back
    Then B sees "never while lost" read within 60 seconds
