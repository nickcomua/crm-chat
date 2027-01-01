@needs:stories
Feature: Stories
  The stories of the people A sees, every account's in one row. A watches
  them unseen: nothing tells their author that A looked. A reply goes to
  the chat with the author, and tells them.

  Background:
    Given A has a chat with B
    And A is online
    And B has a story

  Scenario: B's story is among A's stories
    Then B is among the people with stories

  Scenario: B's story is seen without B being told
    When A watches B's stories
    Then B is not told that A saw B's stories

  Scenario: A replies to B's story
    When A replies "nice story" to B's story
    Then B receives "nice story"

  Scenario: A reacts to B's story, and B sees it
    When A reacts to B's story
    Then B sees A's reaction to B's story
    And B's story shows A's reaction

  Scenario: A's reaction to B's story is still shown after a restart
    When A reacts to B's story
    And A restarts the app
    Then B's story shows A's reaction

  @needs:undoStoryReaction
  Scenario: A takes a reaction to B's story back
    Given A reacts to B's story
    And B sees A's reaction to B's story
    When A takes the reaction to B's story back
    Then B does not see A's reaction to B's story
    And B's story shows no reaction of A's
