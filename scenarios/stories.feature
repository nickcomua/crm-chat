@needs:stories
Feature: Stories
  The stories of the people A sees, every account's in one row. A watches
  them unseen: nothing tells their author that A looked. A reply goes to
  the chat with the author, and tells them.

  Background:
    Given A has a chat with B
    And B has a story
    And A is online

  Scenario: B's story is among A's stories
    Then B is among the people with stories

  Scenario: B's story is seen without B being told
    When A watches B's stories
    Then B is not told that A saw B's stories

  Scenario: A replies to B's story
    When A replies "nice story" to B's story
    Then B receives "nice story"
