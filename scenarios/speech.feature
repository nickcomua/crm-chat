Feature: Voice messages read by the network
  Some networks turn a voice message into text on their own servers. The app
  reads voice messages on the device (scenarios/ui-only/speech.feature); the
  network's way is the second choice, and only within what the network allows
  the account. Asking costs one of the account's tries, so one scenario asks.

  Background:
    Given A has a chat with B
    And A is online

  @needs:speechToText
  Scenario: A knows what the network still reads for A
    Then the network says what it still reads for A

  @needs:speechToText @needs:voice
  Scenario: The network reads a voice message A asks about, or says why not
    When B sends a voice message of 3 seconds
    Then A receives a voice message of 3 seconds from B in the chat with B
    When A has the network read B's last voice message
    Then A has the network's text, or its reason
