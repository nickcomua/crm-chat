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

  # WebKitGTK stops the whole page when a player is closed at a bad moment
  # (web/src/mediaOpening.ts); one whose file still comes has more of them.
  Scenario: A video closed or left while it downloads never stops the page
    Given B sends a long video with sound
    And B sends a long video with sound
    And each piece of a file takes 250 ms to come
    When A opens B's last video and closes it 6 times while it downloads, and the page answers each time
    And A opens B's last video
    And A steps between the last two videos 6 times while they download, and the page answers each time
    Then the clip plays in the viewer, its picture moving on

  Scenario: The app quits while a video downloads
    Given B sends a long video with sound
    And each piece of a file takes 1000 ms to come
    When A opens B's last video
    And A restarts the app
    And A has the chat with B open
    Then the message field is empty

  @needs:streaming
  Scenario: A video kept in two sizes goes on from the same place in the other
    Given B sends a long video kept in two sizes
    When A opens B's last video
    Then the clip plays in the viewer, its picture moving on
    When A picks the smaller video quality
    Then the video goes on from where it was, in that quality

  # Long enough that it has not ended before Pause is tapped.
  Scenario: A video plays in the viewer, pauses, plays on and seeks while held
    Given B sends a long video with sound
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

  Scenario: A video fills the screen, and leaves it
    Given B sends a long video with sound
    When A opens B's last video
    Then the viewer video plays, with Play or Pause and a Seek bar
    When A clicks the viewer's "Full screen"
    Then the viewer's video fills the screen
    When A clicks the viewer's "Leave full screen"
    Then the viewer's video no longer fills the screen

  # The volume bar is for a mouse: a phone has keys for it.
  @needs:wideScreen
  Scenario: The next video is as loud as the last
    Given B sends a long video with sound
    When A opens B's last video
    Then the viewer video plays, with Play or Pause and a Seek bar
    When A sets the viewer's volume to 40 percent
    And A closes the viewer
    And A opens B's last video
    Then the viewer's volume is 40 percent

  # Not the mock's tiny sample: files of the size and make that people post.
  Scenario Outline: A video as people post them plays and seeks, on and back: <video>
    Given B sends <video>
    When A opens B's last video
    Then the clip plays in the viewer, its picture moving on
    When A seeks the viewer's clip on to 35 seconds
    Then the clip plays on from 35 seconds, its picture moving on
    When A seeks the viewer's clip back to 2 seconds
    Then the clip plays on from 2 seconds, its picture moving on

    Examples:
      | video                            |
      | a long video with sound          |
      | a long video with its index last |
      | a long video without sound       |
      | a portrait video                 |

  Scenario: A very small video's controls are not squeezed over it
    Given B sends a very small video
    When A opens B's last video
    Then the clip plays in the viewer, its picture moving on
    And the viewer's controls have room and leave the video's middle free

  Scenario: A video in a channel's post plays
    Given A is in the channel "Test channel"
    And B posts a long video with its index last in the channel "Test channel"
    When A opens the channel "Test channel"
    And A opens B's last video
    Then the clip plays in the viewer, its picture moving on

  Scenario: A video in an album plays
    Given B sends an album of a long video with sound and a photo
    When A opens the video in B's last album
    Then the clip plays in the viewer, its picture moving on

  Scenario: A video that cannot be played says so, and can be saved
    Given B sends a video of an unknown format
    When A opens B's last video
    Then the viewer says the video doesn't play here, and offers to save it
    And the viewer shows no video controls
    When A clicks the viewer's Save video
    Then Downloads has the video, whole
    And a notice says where it was saved

  Scenario: Past a video that cannot be played, the viewer steps on and back
    Given B sends a long video with sound
    And B sends a video of an unknown format
    When A opens B's last video
    Then the viewer says the video doesn't play here, and offers to save it
    When A steps to the previous one in the viewer
    Then the clip plays in the viewer, its picture moving on
    And the viewer shows its video controls
    When A steps to the next one in the viewer
    Then the viewer says the video doesn't play here, and offers to save it
    And the viewer shows no video controls

  Scenario: A video that cannot be loaded says so, and does not load for ever
    Given B sends a long video with sound
    And the network has lost the video B sent
    When A opens B's last video
    Then the viewer says the video doesn't play here, and offers to save it

  @shell:desktop
  Scenario: A video that could not be loaded is saved once it can be
    Given B sends a long video with sound
    And the network has lost the video B sent
    When A opens B's last video
    Then the viewer says the video doesn't play here, and offers to save it
    When the network has that video again
    And A clicks the viewer's Save video
    Then a notice says where it was saved

  Scenario: A round video message full screen goes on from where its circle was
    Given B sends a round video message
    And A plays the round video message for 2 seconds
    When A opens the round video message full screen
    Then it plays on from at least 2 seconds, not from the start
    And the circle in the chat shows a still, so one copy plays
    And its controls show under the circle, outside its clip
    When A taps the controls' Pause
    Then it is paused

  # Where the network gives a file by pieces the video plays at once instead
  # (chat-view.feature).
  @needs:largeFiles @needs:noStreaming
  Scenario: A big video shows its download progress over the preview, then plays
    Given B sends a video of 70 MB
    When A opens B's last video
    Then the download progress is centred over a full-size preview
    And the video plays once downloaded
