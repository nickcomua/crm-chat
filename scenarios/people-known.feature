@needs:people
Feature: People A knows
  What A can do about someone it already writes with: find them on the
  network by name or number, and block and unblock them. Each change is
  undone at the end.

  Background:
    Given A has a chat with B
    And A is online

  @needs:matchContacts
  Scenario: Finding B by number
    When A looks for B's number on the network
    Then B is among the people A found

  @needs:blocking
  Scenario: Blocking B, and unblocking
    Given B is not blocked
    When A blocks B
    Then B is blocked
    When A unblocks B
    Then B is not blocked
    When B sends "after the block"
    Then A sees "after the block" from B in the chat with B
