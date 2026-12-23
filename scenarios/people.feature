@needs:people @needs:thirdAccount
Feature: People
  A finds someone on the network who is not among A's chats, writes to
  them, asks them to be friends and answers those who ask. Nothing goes to
  the network before A asks it, and each change is undone at the end.

  Background:
    Given B is a stranger to A
    And A is online

  Scenario: Finding someone by name
    When A looks for B on the network
    Then B is among the people A found

  Scenario: Writing to someone found
    Given A looks for B on the network
    When A writes "hello from the search" to B from the people found
    Then B receives "hello from the search"

  Scenario: Asking to be friends, and taking it back
    Given A looks for B on the network
    When A asks B to be friends
    Then A has asked B to be friends
    When A takes back the request to B
    Then A has not asked B to be friends

  Scenario: B accepts A's request
    Given A looks for B on the network
    And A asks B to be friends
    When B accepts A's request
    Then B is A's friend
    When A removes B from friends
    Then B is not A's friend

  Scenario: B asks, and A declines
    When B asks A to be friends
    Then B is among the people asking A
    When A declines B's request
    Then B is not among the people asking A
    And B is not A's friend

  Scenario: B asks, and A accepts
    Given B asks A to be friends
    And B is among the people asking A
    When A accepts B's request
    Then B is A's friend
    And B is not among the people asking A
    When A removes B from friends
    Then B is not A's friend

  @needs:blocking
  Scenario: Blocking and unblocking
    Given A looks for B on the network
    When A blocks B
    Then B is blocked
    When A unblocks B
    Then B is not blocked
