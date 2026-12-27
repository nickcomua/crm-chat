@needs:linkMedia
Feature: Playing what a link leads to
  # TikTok, Instagram and YouTube links have a play button, which downloads
  # the media in the app and plays it (docs/plans/networks.md, "Link media").
  # The files are made here, in the shapes the sites serve them.

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open

  Scenario Outline: One press plays a link's video: <link>
    Given B sends the link of <link>
    When A presses the link's play button once
    Then the clip plays in the viewer, its picture moving on
    When A seeks the viewer's clip on to 35 seconds
    Then the clip plays on from 35 seconds, its picture moving on

    Examples:
      | link              |
      | a YouTube Short   |
      | an Instagram reel |

  Scenario: One press plays a link's song
    Given B sends the link of a YouTube Music song
    When A presses the link's play button once
    Then the player bar plays the song, its time moving on
