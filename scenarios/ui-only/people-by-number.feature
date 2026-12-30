@needs:people @needs:matchContacts @needs:thirdAccount
Feature: Someone who is known by a phone number only
  A number is asked of the network when A asks, and not while it is typed.
  Who has it opens as a chat to write to; where nobody can be found by it,
  the page says so in the network's own words.

  Background:
    Given B is a stranger to A
    And A is online

  Scenario: Writing to a number
    Given A looks for B's number on the network
    And B is among the people A found
    When A writes "hello by number" to B from the people found
    Then B receives "hello by number"

  Scenario: A number nobody can be found by
    Given nobody can be found by the next number A looks for
    When A looks for "+1 555 010 0199" on the network
    Then the page says that nobody can be found by this number
    And B is not among the people A found
    When A looks for B's number on the network
    Then B is among the people A found

  Scenario: A new chat with a number
    When A looks for B's number in New chat
    And A writes "hello from New chat" to B from the people found
    Then New chat is closed
    And B receives "hello from New chat"

  Scenario: A new chat with a number as it is dialled from abroad
    When A looks for B's number in New chat, written with 00
    And A writes "hello by 00" to B from the people found
    Then B receives "hello by 00"

  Scenario: A new chat with a number nobody can be found by
    Given nobody can be found by the next number A looks for
    When A looks for "+1 555 010 0199" in New chat
    Then the page says that nobody can be found by this number
