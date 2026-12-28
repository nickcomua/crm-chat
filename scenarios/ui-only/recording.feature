Feature: Recording voice and round video messages
  Held, the record button records; locked, it keeps recording; dragged
  away, it cancels; afterwards the camera and microphone are off.

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open

  @needs:voice
  Scenario: Recording and sending a 10 second voice message
    When A holds the record button and locks it
    Then the recording shows the microphone level
    When A records for 10 seconds and taps Send
    Then A's last voice message is marked sent within 5 seconds
    And the voice message shows its waveform
    And A's last voice message plays

  @needs:roundVideo
  Scenario: A click switches to a round video message, or says the shell cannot record one
    When A clicks the record button
    Then the record button records a round video message, or A is told this shell cannot record one

  @needs:roundVideo
  Scenario: Recording a round video message in a circle
    Given A's device has a camera
    And the record button records a round video message
    When A holds the record button and locks it
    Then a circle over the thread shows the camera
    And the bar counts the time, with Cancel
    When A taps Send
    Then A's last round video message plays in its circle
    And the circle goes
    And the camera and microphone are off

  @needs:roundVideo
  Scenario: A round video message keeps its picture as the network takes it
    Given A's device has a camera
    And the record button records a round video message
    And A's next message takes 8 seconds to reach the network
    When A holds the record button and locks it
    And the bar counts the time, with Cancel
    And A taps Send
    Then A's last round video message plays in its circle
    When A's last round video message is marked sent within 30 seconds
    Then its circle is the one that played

  @needs:roundVideo
  Scenario: Send is heard while the page is busy
    Given A's device has a camera
    And the record button records a round video message
    When A holds the record button and locks it
    And the bar counts the time, with Cancel
    And A taps Send while the page is busy for half a second
    Then A's last round video message plays in its circle
    And the circle goes

  @needs:roundVideo
  Scenario: Dragging far to the left cancels a recording
    Given A's device has a camera
    And the record button records a round video message
    When A holds the record button and drags it far to the left
    Then the recording says "Release to cancel"
    When A lets go
    Then nothing is sent
    And the camera and microphone are off

  @shell:desktop @needs:roundVideo
  Scenario: With no camera, holding the button says so
    Given the record button records a round video message
    When A holds the record button
    Then A is told there is no camera
