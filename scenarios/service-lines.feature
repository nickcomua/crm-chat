@needs:serviceLines
Feature: What happened in a chat is told in a line
  Who joined, what was pinned, a missed call: the network has these among
  the messages, and the chat shows each as a grey line of its own.

  Background:
    Given A has a chat with B
    And A is online

  @needs:pinMessages
  Scenario: The other side pinned a message
    Given A sends "pin and tell" to the chat with B
    When B pins "pin and tell"
    Then the chat with B tells that B "pinned a message" within 15 seconds

  @needs:autoDelete
  Scenario: Setting the auto-delete timer is told, and turning it off
    When A sets auto-delete in the chat with B to 1 day
    Then the chat with B tells that A "set messages to disappear after 1 day" within 15 seconds
    When A turns auto-delete off in the chat with B
    Then the chat with B tells that A "turned off disappearing messages" within 15 seconds

  @needs:groupAdmin
  Scenario: Someone who leaves a group is told of in it
    When A makes a group "Left by B" with B
    Then the group "Left by B" is in the chat list
    When B leaves the group "Left by B"
    Then the group "Left by B" tells that B "left" within 15 seconds
