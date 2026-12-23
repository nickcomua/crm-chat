@needs:typing
Feature: Typing and recording status
  What one side is doing shows to the other while it lasts, and goes
  when it stops. A network may tell only an app on screen, from a moment
  after it shows (WhatsApp does), so both are there for a while first.
  Discord never says that someone stopped: it goes after ten seconds.

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open
    And B comes online
    And 3 seconds pass

  Scenario: B typing shows here, and goes when B stops
    When B starts typing
    Then A sees B typing in the chat with B within 3 seconds
    When B stops typing
    Then A no longer sees B typing in the chat with B within 12 seconds

  Scenario: A typing shows to B, and goes when A stops
    When A starts typing in the chat with B
    Then B sees A typing within 3 seconds
    When A stops typing in the chat with B
    Then B no longer sees A typing within 12 seconds

  Scenario: Typing goes when the message arrives
    When B starts typing
    And B sends "done typing"
    Then A sees "done typing" from B in the chat with B
    And A no longer sees B typing in the chat with B within 3 seconds

  @needs:recordingStatus
  Scenario: Recording a voice message shows, both ways
    When B starts recording a voice message
    Then A sees B recording a voice message in the chat with B within 3 seconds
    When A starts recording a voice message in the chat with B
    Then B sees A recording a voice message within 3 seconds

  @needs:groups
  Scenario: Typing in a group names who is typing
    Given A and B are in the group "Test group"
    When B starts typing in the group "Test group"
    Then A sees B typing in the group "Test group" within 3 seconds
