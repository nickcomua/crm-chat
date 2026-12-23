Feature: Grey lines and messages that cannot be shown
  The mock tells of things no other scenario brings about.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: Someone who left the group is told of in the chat and in the list
    When B leaves a line in the group "Test group" that it left
    Then the group "Test group" tells that B "left"

  Scenario: A kind of message the app cannot show is named
    When B sends a message of the kind "Interactive message" to the chat with A
    Then the chat with B names a message of the kind "Interactive message"
