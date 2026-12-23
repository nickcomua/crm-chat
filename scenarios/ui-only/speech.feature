Feature: Voice messages as text, on this device
  A voice or round video message is read on the device, on every network,
  once A has downloaded a model for its language. What recognises here only
  pretends, and serves its own models; the real one is measured in
  docs/plans/voice-to-text.md.

  Background:
    Given A has a chat with B
    And A is online

  @shell:desktop
  Scenario: The first message asks for a language, which is then used
    When B sends a voice message of 3 seconds
    And A asks for the text of B's last voice message
    Then the text of B's last voice message says "download the languages you need"
    When A chooses languages from there
    Then the languages offer "English" for download
    When A downloads "English"
    Then "English" is on this device
    And the text of B's last voice message says "This was heard on the device."
    When A asks for the text of B's last voice message
    Then B's last voice message shows no text
    When A asks for the text of B's last voice message
    Then the text of B's last voice message says "This was heard on the device."
    And the network read nothing for A

  @shell:desktop
  Scenario: A message heard in the wrong language is read again
    Given A has downloaded "English"
    When B sends a voice message of 3 seconds
    And A asks for the text of B's last voice message
    Then B's last voice message was read in "English"
    When A has B's last voice message read again as "Ukrainian"
    Then B's last voice message was read in "Ukrainian"
    And the text of B's last voice message says "This was heard on the device."

  @shell:desktop
  Scenario: A round video message is read too, and the text is kept
    Given A has downloaded "English"
    When B sends a round video message
    And A asks for the text of B's last round video message
    Then the text of B's last round video message says "This was heard on the device."
    When A restarts the app
    Then the text of B's last round video message says "This was heard on the device."

  @shell:desktop
  Scenario: Reading is stopped
    Given A has downloaded "English"
    When B sends a voice message of 3 seconds
    And A asks for the text of B's last voice message
    And A stops the reading
    Then B's last voice message shows no text

  @shell:desktop
  Scenario: A download is stopped, and all languages are deleted
    When A starts downloading "French" and stops it
    Then the languages offer "French" for download
    Given A has downloaded "English"
    When A deletes all languages
    Then the languages offer "English" for download

  @shell:desktop @needs:speechToText
  Scenario: The network reads only once A chose it
    Given A lets the network read voice messages
    When B sends a voice message of 3 seconds
    And A asks for the text of B's last voice message
    Then the text of B's last voice message says "What the network heard"
    And the network read 1 message for A
