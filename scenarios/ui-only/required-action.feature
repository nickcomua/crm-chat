Feature: A network that wants the person to do something first
  A checkpoint, a consent page, a phone number to verify: the network stops
  serving the account until the person has done it on the network's own
  site. The account is paused, not logged out, and nothing is lost.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: The account says it is paused and goes on once the person has done it
    When the network wants A to confirm something on its own site
    Then the chat list says the account is paused, with the network's page to open
    When A sends "waits for me" to the chat with B
    And A says in the chat list that it is done
    Then the account stays paused
    When A has confirmed it on the network's site
    And A says in the chat list that it is done
    Then the chat list no longer says the account is paused
    And A's connection reports ready within 30 seconds
    And B has "waits for me" exactly once
