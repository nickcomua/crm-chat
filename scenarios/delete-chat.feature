@needs:deleteChat @last
Feature: Deleting a chat
  Delete chat takes the chat from A's list and its messages from A. It
  goes for B too only when A ticks "Also delete for B", where the network
  can. B's next message brings the chat back.
  Last of a run, since it takes the history the other scenarios read.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: Deleting a chat for A only
    Given B sends "before the delete"
    And A sees "before the delete" from B in the chat with B
    When A deletes the chat with B
    Then the chat with B is not in the chat list
    When B sends "after the delete"
    Then the chat with B is in the chat list
    And A sees "after the delete" from B in the chat with B
    And "before the delete" is gone from the chat with B

  @needs:deleteForBoth
  Scenario: Deleting a chat for both sides
    Given B sends "gone for both"
    And A sees "gone for both" from B in the chat with B
    And the chat with B can be deleted for B too
    When A deletes the chat with B for both sides
    Then the chat with B is not in the chat list
    And B no longer has "gone for both"
    When B sends "starting anew"
    Then the chat with B is in the chat list
