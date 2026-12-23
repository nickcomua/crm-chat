Feature: What was said as the app closed
  The message field is emptied before the network has the text. An app that
  is closed in that moment first hands over what was said; what the network
  still does not have comes back to the message field, and the page says so.

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open

  @shell:desktop
  Scenario: A message sent as the app closes is sent all the same
    Given A's next message takes 1.5 seconds to reach the network
    When A types "just in time" and presses Enter
    And A restarts the app
    And A has the chat with B open
    Then A has "just in time" exactly once in the chat with B
    And B has "just in time" exactly once
    And the message field is empty

  Scenario: A message the app closed on comes back to the message field
    Given A's next message takes 60 seconds to reach the network
    When A types "not in time" and presses Enter
    And A restarts the app
    Then the page says a message to B is back in the message field
    When A has the chat with B open
    Then the message field reads "not in time"
    And B does not have "not in time"

  @needs:scheduled @shell:desktop
  Scenario: A message scheduled as the app closes is scheduled all the same
    Given A's next message takes 1.5 seconds to reach the network
    When A schedules "later, in time" in the chat with B for 30 minutes from now
    And A restarts the app
    Then "later, in time" is scheduled in the chat with B for 28 to 31 minutes from now
    And the message field is empty

  @needs:scheduled
  Scenario: A message the app closed on before it was scheduled comes back
    Given A's next message takes 60 seconds to reach the network
    When A schedules "later, not in time" in the chat with B for 30 minutes from now
    And A restarts the app
    Then the page says a message to B is back in the message field
    When A has the chat with B open
    Then the message field reads "later, not in time"
    And the chat with B has 0 scheduled messages
