@needs:mute @needs:muteFor
Feature: A chat muted for a time
  The mute ends by itself, at the network's hour and not at the app's: also on
  A's other device, and where the app was closed in between. A clock is waited
  for here, so the mock's page has these in `ui-only/choices.feature` with a
  clock of its own.

  An open app hears of the end as well, or the row would keep its mark until
  something else happens in the chat. WhatsApp tells nothing at that moment:
  the app looks at its clock once a minute, hence 90 seconds.

  Background:
    Given A has a chat with B
    And A is online
    And A reads the chat with B

  Scenario: A mute for a time ends by itself, and the open app shows it
    When A mutes the chat with B for 60 seconds
    Then the chat with B is muted
    And A's open app shows the chat with B muted
    When 40 seconds pass
    Then the chat with B is muted
    And the chat with B is not muted within 90 seconds
    And A's open app shows the chat with B not muted within 90 seconds

  @needs:secondSession
  Scenario: A mute for a time ends on A's other device too
    When A mutes the chat with B for 60 seconds
    Then A elsewhere sees the chat with B muted
    And A elsewhere sees the chat with B not muted within 120 seconds

  Scenario: A mute for good outlasts one for a time
    When A mutes the chat with B for 30 seconds
    Then the chat with B is muted
    When A mutes the chat with B
    And 45 seconds pass
    Then the chat with B is muted
    And A's open app shows the chat with B muted
    When A unmutes the chat with B
    Then the chat with B is not muted
    And A's open app shows the chat with B not muted

  Scenario: A mute for a time outlasts a restart, and still ends
    When A mutes the chat with B for 60 seconds
    Then the chat with B is muted
    When A restarts the app
    Then the chat with B is muted
    And the chat with B is not muted within 120 seconds
    And A's open app shows the chat with B not muted within 90 seconds
