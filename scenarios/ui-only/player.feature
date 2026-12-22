Feature: The player
  One thing plays at a time; the player bar shows it, seeks, speeds up,
  goes on to the next voice message, and stops when closed.

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open
    And B sends 2 voice messages
    And B sends a round video message

  Scenario: A voice message plays in the player bar, with its waveform
    When A plays the first voice message
    Then the voice message shows its waveform
    And the waveform fills as it plays
    And the player bar shows the voice message
    When A taps the middle of the waveform
    Then it plays from about half way within 10 seconds

  # It started from the beginning when nothing played before.
  Scenario: A voice message not played yet starts where its waveform is tapped
    When A taps the middle of the waveform
    Then it plays from about half way within 10 seconds
    And it never plays from its start

  Scenario: The bar speeds it up, pauses it, and stops when closed
    Given A plays the first voice message
    When A taps the bar's speed
    Then it plays faster than 1x
    When A taps Pause
    Then it is paused
    When A closes the player bar
    Then nothing plays

  Scenario: One thing plays at a time
    Given A plays the first voice message
    When A plays the second voice message
    Then the first voice message is paused
    When A plays the round video message
    Then the second voice message is paused
    And the player bar shows the round video message
    When A plays the first voice message
    Then the round video message is paused

  Scenario: A voice message plays on into the next
    When A plays the first voice message to its end
    Then the second voice message plays
    And the player bar has no next track

  Scenario: Dragging the bar's Seek moves it while held
    Given A plays the first voice message
    When A drags the bar's Seek to the middle and holds it
    Then the playing position follows the handle while it is held
    When A lets go
    Then it plays on from there

  Scenario: The bar's Previous and Next move between voice messages
    Given A plays the second voice message
    When A taps Previous
    Then the first voice message plays
    When A taps Next
    Then the second voice message plays

  Scenario: A new voice message shows it has not been played, and the dot goes
    Then the first voice message shows it has not been played
    When A plays the first voice message
    Then the first voice message no longer shows it has not been played

  Scenario: A round video message plays in its circle, with a ring
    When A plays the round video message
    Then the round video message plays
    And its progress ring fills
    When A taps a quarter of the way round the ring
    Then it plays from about a quarter of the way
    When A taps the circle
    Then it is paused
