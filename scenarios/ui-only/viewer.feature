Feature: The media viewer
  Photos open full screen and zoom without zooming the page; videos have
  Play, Pause and Seek; a round video message goes full screen from where
  it was.

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open

  Scenario: A photo opens large and closes on Escape
    Given B sends a photo
    When A opens B's last photo
    Then the viewer shows the photo larger than half the screen
    When A presses Escape
    Then the viewer is closed

  Scenario Outline: Zooming a photo zooms the photo, never the page
    Given B sends a photo
    And A opens B's last photo
    When A zooms in by <gesture>
    Then the photo is zoomed more than 1.2x
    And the page is not zoomed
    When A zooms out by <gesture>
    Then the photo is not zoomed

    Examples:
      | gesture                        |
      | Ctrl and the wheel             |
      | a double click                 |
      | a Ctrl and wheel page event    |

    @shell:web @shell:android
    Examples: touch
      | gesture    |
      | a pinch    |
      | a double tap |

  Scenario: The chat keeps its layout once the viewer closes
    Given B sends a photo
    And A opens B's last photo
    And A zooms in by a double click
    When A closes the viewer
    Then the page is not zoomed
    And the chat has the same width and the composer is in place

  Scenario: A video plays in the viewer, pauses, plays on and seeks while held
    Given B sends a video
    When A opens B's last video
    Then the viewer video plays, with Play or Pause and a Seek bar
    When A taps Pause
    Then the viewer video is paused
    When A taps Play
    Then the viewer video plays on from where it paused
    When A drags the viewer's Seek to the middle and holds it
    Then the video's position follows the handle while it is held
    When A lets go
    Then it plays on from there

  Scenario: A round video message full screen goes on from where its circle was
    Given B sends a round video message
    And A plays the round video message for 2 seconds
    When A opens the round video message full screen
    Then it plays on from at least 2 seconds, not from the start
    And the circle in the chat shows a still, so one copy plays
    And its controls show under the circle, outside its clip
    When A taps the controls' Pause
    Then it is paused

  @needs:largeFiles
  Scenario: A big video shows its download progress over the preview, then plays
    Given B sends a video of 70 MB
    When A opens B's last video
    Then the download progress is centred over a full-size preview
    And the video plays once downloaded
