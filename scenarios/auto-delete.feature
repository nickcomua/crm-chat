@needs:autoDelete
Feature: Auto-delete
  A chat's timer for deleting new messages is the network's, so B sees
  what A set.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: Setting the timer to a day, then off
    When A sets auto-delete in the chat with B to 1 day
    Then the chat with B deletes new messages after 86400 seconds
    And B sees the chat with A delete new messages after 86400 seconds
    When A turns auto-delete off in the chat with B
    Then the chat with B keeps new messages
    And B sees the chat with A keep new messages

  @needs:newChatTimer @needs:groupAdmin
  Scenario: A new chat starts with the timer A chose for new chats
    When A sets auto-delete in new chats to 1 day
    And A makes a group "Short lived" with B
    Then the group "Short lived" deletes new messages after 86400 seconds
    And A's old timer for new chats is put back
