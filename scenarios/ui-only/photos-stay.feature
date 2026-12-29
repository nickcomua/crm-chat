Feature: Pictures that fail come after all
  A picture's file can fail for a moment: its address has expired, the
  network is away, the phone is short of memory. The page asks for it again
  by itself, and only when that is of no use offers a tap. No picture shows
  as the web view's broken icon, and none needs the app to start again.

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open

  Scenario Outline: A photo whose first request meets <fault> shows by itself
    Given each picture's first request meets <fault>
    When B sends a photo
    Then B's last photo shows by itself
    And no picture shows as broken

    Examples:
      | fault                     |
      | an expired address        |
      | a network that is away    |
      | an error of the network   |
      | bytes that are no picture |

  Scenario: Every photo of an album shows, each asked for once more
    Given each picture's first request meets an expired address
    When B sends an album of 4 photos
    Then all 4 photos of B's album show by themselves

  Scenario: A photo that cannot be had offers a tap, which works
    Given every picture's request meets an expired address
    When B sends a photo
    Then B's last photo asks for a tap to load again
    And no picture shows as broken
    When the network gives its pictures again
    And A taps it to load again
    Then B's last photo shows by itself

  Scenario: A photo that was given up comes when it is seen again
    Given every picture's request meets an expired address
    When B sends a photo
    Then B's last photo asks for a tap to load again
    When the network gives its pictures again
    And A leaves the chat for 16 seconds
    And A opens the chat with B again
    Then B's last photo shows by itself

  Scenario: A photo that was given up comes with the network
    Given every picture's request meets a network that is away
    When B sends a photo
    Then B's last photo asks for a tap to load again
    When the network gives its pictures again
    And A loses its network
    And A's network comes back
    Then B's last photo shows by itself

  # WebKitGTK goes on drawing a picture whose file was taken away.
  @shell:web @shell:android
  Scenario: A photo on the screen whose file goes is fetched anew
    When B sends a photo
    Then B's last photo shows by itself
    When the page loses every picture it holds
    Then B's last photo shows by itself
    And no picture shows as broken

  @shell:web @shell:android @needs:photos
  Scenario: A photo just sent stays when the picked file goes
    When A sends a small photo through the paper clip
    Then A's last photo shows a still once sent
    When the page loses every picture it holds
    Then A's last photo still shows
    And no picture shows as broken

  Scenario: A photo no web view can draw shows no broken icon
    When B sends a photo no web view can draw
    Then B's last photo says it cannot be shown here
    And no picture shows as broken

  @shell:web @shell:android
  Scenario: The viewer offers the tap too
    When B sends a photo
    Then B's last photo shows by itself
    When every picture's request meets an expired address
    And A opens B's last photo
    And the page loses every picture it holds
    Then the photo in the viewer asks for a tap to load again
    And no picture shows as broken
    When the network gives its pictures again
    And A taps the photo in the viewer to load it again
    Then the viewer shows the whole photo

  @needs:stories
  Scenario: A story waits for its photo, and offers the tap too
    Given B takes all B's stories down
    And B puts up a photo as a story
    And every picture's request meets an expired address
    When A opens B's story
    Then the story asks for a tap to load again
    When the network gives its pictures again
    And A taps the story to load it again
    Then the story shows its photo

  # The app keeps the last failures itself: the phone's log is gone long before
  # anybody looks.
  Scenario: The settings tell of a picture that failed, also after a restart
    Given each picture's first request meets an expired address
    When B sends a photo
    Then B's last photo shows by itself
    And the settings tell that a picture was refused and came again
    When A restarts the app
    Then the settings tell that a picture was refused and came again

  @needs:photos
  Scenario: The settings tell of a photo that was not sent
    Given the network refuses A's next message at once
    When A sends a small photo through the paper clip
    Then A's last photo is marked not sent
    And the settings tell that a photo was not sent
