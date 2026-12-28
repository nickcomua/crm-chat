Feature: What was done by mistake, or did not go
  A chat put away can be brought back at once, what the network refuses is
  not shown as done, and what cannot be taken back asks first
  (docs/plans/usability.md).

  Background:
    Given A has a chat with B
    And A is online

  @needs:archive
  Scenario: Undo brings an archived chat back
    When A archives the chat with B
    Then the page offers Undo for the chat put away
    When A presses Undo
    Then the chat with B is in the chat list again

  @needs:archive
  Scenario: A refused archiving puts the chat back and says why
    Given the network refuses A's next archiving
    When A archives the chat with B
    Then the page says the network said no
    And what went wrong covers no folder of the chat list
    And the chat with B is in the chat list again
    And the page offers no Undo

  @needs:delete
  Scenario: What went wrong hides no name and goes with its cross
    Given A sends "as it was" to the chat with B
    And "as it was" is marked sent within 10 seconds
    And the network refuses A's next deletion
    When A deletes "as it was" as its Delete dialog offers
    Then the page says the network said no
    And what went wrong stands under the header of the chat with B
    When A dismisses what went wrong
    Then the page says nothing went wrong

  @needs:search
  Scenario: What was searched for stays when a message found is opened
    Given B sends "the red umbrella"
    And B sends "the red bicycle"
    When A searches all chats for "the red"
    And A opens "the red umbrella" among those found
    Then "the red umbrella" shows highlighted
    When A returns to what was found
    And A opens "the red bicycle" among those found
    Then "the red bicycle" shows highlighted

  @needs:failedSends
  Scenario: The list does not call a refused message sent
    Given the network refuses A's next message
    When A sends "it will not go" to the chat with B
    Then "it will not go" is marked failed
    And the row of the chat with B says that a message was not sent

  @needs:deleteChat
  Scenario: A chat is deleted from its row, which asks first
    When A chooses Delete chat in the menu of the row of the chat with B
    Then the page asks before it deletes the chat with B
    When A cancels it
    Then the chat with B is in the chat list again

  Scenario: An open chat says that there is no network
    Given A has the chat with B open
    When A loses its network
    Then the header of the open chat says it waits for the network
    When A's network comes back
    Then the header of the open chat says so no more
