Feature: Photos and videos edited before they are sent
  The preview's pencil opens the editor. What is sent is a new file, made on
  the device, so it is the same on every network; the picked file stays as it
  was.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: A photo is turned, cropped, drawn and written on
    When A picks a photo to send
    And A opens the editor
    And A turns the photo
    And A crops it to "Square"
    And A draws a line in "Green"
    And A writes "Hello there" on it in "Blue"
    And A finishes editing
    Then the photo to send is square
    When A presses Send in the preview
    Then A's sent photo is square, with "Green" and "Blue" on it
    And the picked file is as it was

  Scenario: Edits can be taken back, given up, and changed again
    When A picks a photo to send
    And A opens the editor
    And A crops it to "Square"
    And A takes the last edit back
    And A finishes editing
    Then the photo to send has its own shape
    When A opens the editor
    And A crops it to "Square"
    And A leaves the editor
    Then the photo to send has its own shape
    When A opens the editor
    And A crops it to "Square"
    And A finishes editing
    And A opens the editor
    And A turns the photo
    And A crops it to "Original"
    And A finishes editing
    Then the photo to send lies on its side

  Scenario: A video is shortened, and its cover chosen
    When A picks a video to send
    And A opens the editor
    And A moves the video's "Start" to 1 second
    And A moves the video's "Cover" to 1.5 seconds
    Then the editor says the video lasts "0:01.0"
    When A finishes editing
    Then the video to send lasts 1 second
    When A presses Send in the preview
    Then A's sent video lasts 1 second
    And the picked file is as it was
