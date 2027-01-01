Feature: Videos and music sent as plain files
  People send videos and music as files, and their apps often give them a
  wrong type, or none, or no ending. They play where they are, by one press,
  like the network's own (docs/plans/media-playback.md).

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open

  Scenario Outline: A video sent as a file plays by one press: <file>
    Given B sends <file> as a plain file
    When A presses that file's button once
    Then the clip plays in the viewer, its picture moving on
    When A seeks the viewer's clip on to 35 seconds
    Then the clip plays on from 35 seconds, its picture moving on

    Examples:
      | file                           |
      | an MP4 file                    |
      | a MOV file of no known type    |
      | an MKV file                    |
      | a video with no ending or type |

  # A browser has no player for these.
  @shell:desktop
  Scenario Outline: A video of an older kind plays in the desktop app: <file>
    Given B sends <file> as a plain file
    When A presses that file's button once
    Then the clip plays in the viewer, its picture moving on

    Examples:
      | file                 |
      | an AVI file          |
      | a camera recording   |
      | a Windows Media file |

  Scenario Outline: Music sent as a file plays by one press: <file>
    Given B sends <file> as a plain file
    When A presses that file's button once
    Then the player bar plays the song, its time moving on

    Examples:
      | file                           |
      | a FLAC file                    |
      | an MP3 file of no known type   |
      | a sound with no ending or type |

  @shell:desktop
  Scenario: A file of no known type that does not play is saved, as any file
    Given B sends a plain file "report" of no known type, which is text
    When A presses that file's button once
    Then Downloads has the document, whole
