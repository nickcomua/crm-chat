Feature: New messages as the desktop's notifications

  Background:
    Given A has a chat with B
    And A is online

  Scenario: A message of a chat that is not open is told, and opening the chat takes it down
    When B sends "are you there"
    Then the desktop shows "are you there" from the chat with B
    And that notification has a picture
    And the icon counts 1 message
    When A opens the chat with B
    Then the desktop shows no notification of the chat with B
    And the icon counts 0 messages

  Scenario: A muted chat is not told
    Given A mutes the chat with B
    When B sends "quietly"
    And the preview of the chat with B reads "quietly"
    Then the desktop shows no notification of the chat with B
    And the icon counts 0 messages
