@needs:people @needs:ownUsername
Feature: Looking for one's own account
  Whoever looks for their own username or number is told that this is them,
  and not that nobody has it.

  Background:
    Given A is online

  Scenario: A's own username
    When A looks for "@a_mock" on the network
    Then A alone is found, as A's own account

  Scenario: A's own number
    When A looks for "+1 555 0101" in New chat
    Then A alone is found, as A's own account
