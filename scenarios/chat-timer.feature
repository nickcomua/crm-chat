@needs:chatTimer
Feature: A chat with disappearing messages
  A chat's timer goes with every message sent into it: the network does not
  add it. B sets it, and what A sends has it from then on.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: What A sends goes when the chat's timer says
    When B sets the chat with A to delete new messages after 1 day
    And A sends "timed" to the chat with B
    Then B's copy of "timed" goes after 86400 seconds
    When A replies to "timed" with "timed answer"
    Then B's copy of "timed answer" goes after 86400 seconds
    When A sends a photo to the chat with B
    Then B's copy of A's last photo goes after 86400 seconds
    When B sets the chat with A to keep new messages
    And A sends "kept" to the chat with B
    Then B's copy of "kept" stays

  @needs:edits
  Scenario: An edited message keeps its timer
    Given B sets the chat with A to delete new messages after 1 day
    And A sends "first words" to the chat with B
    When A edits "first words" to "second words"
    Then B sees "first words" edited to "second words"
    And B's copy of "second words" goes after 86400 seconds
    When B sets the chat with A to keep new messages
    And A sends "after" to the chat with B
    Then B's copy of "after" stays
