Feature: Photos, videos, voice messages and files
  Each kind arrives as itself and downloads whole, the same bytes that
  were sent; each kind A sends reaches B as that kind.

  Background:
    Given A has a chat with B
    And A is online

  Scenario Outline: Receiving a <kind>
    When B sends a <kind>
    Then A receives a <kind> from B in the chat with B within 30 seconds
    And B's last <kind> downloads whole, with the bytes B sent

    Examples:
      | kind                |
      | photo               |
      | video               |
      | document            |
      | music file          |
      | GIF                 |

    @needs:voice
    Examples: voice messages
      | kind          |
      | voice message |

    @needs:roundVideo
    Examples: round video messages
      | kind                |
      | round video message |

  Scenario Outline: Sending a <kind>
    When A sends a <kind> to the chat with B
    Then A's last <kind> is marked sent within 60 seconds
    And B receives a <kind> with the bytes A sent

    @needs:photos
    Examples: photos and videos
      | kind  |
      | photo |
      | video |
      | GIF   |

    @needs:files
    Examples: files
      | kind       |
      | document   |
      | music file |

    @needs:voice
    Examples: voice messages
      | kind          |
      | voice message |

    @needs:roundVideo
    Examples: round video messages
      | kind                |
      | round video message |

  # A photo: Messenger takes a caption with a photo or a video only.
  @needs:mediaCaptions
  Scenario: A caption comes with its file
    When B sends a photo with the caption "the notes"
    Then A receives a photo from B in the chat with B
    And B's last photo has the caption "the notes"
    And the preview of the chat with B reads "the notes"

  @needs:voice
  Scenario: A 10 second voice message is sent quickly and keeps its length
    When A sends a voice message of 10 seconds to the chat with B
    Then A's last voice message is marked sent within 5 seconds
    And B receives a voice message of 10 seconds

  @needs:voice
  Scenario: B's voice message keeps its length
    When B sends a voice message of 10 seconds
    Then A receives a voice message of 10 seconds from B in the chat with B

  @needs:albums
  Scenario: An album arrives as one group
    When B sends an album of 3 photos
    Then A receives an album of 3 photos from B in the chat with B

  # Telegram: each photo of an album is a message of its own, counted unread.
  # On Discord the album is one message.
  @needs:albums @needs:albumMessages
  Scenario: Each photo of an album counts as unread
    When B sends an album of 3 photos
    Then the chat with B shows 3 unread

  @needs:mixedFiles @needs:edit
  Scenario: A message with several files shows them all, also after an edit
    When B sends a photo and a document with the caption "both files"
    Then A receives a photo from B in the chat with B
    And A receives a document from B in the chat with B
    And B's last photo has the caption "both files"
    And B's last photo downloads whole, with the bytes B sent
    And B's last document downloads whole, with the bytes B sent
    When B edits "both files" to "still both"
    Then B's last photo has the caption "still both"
    And B's last photo downloads whole, with the bytes B sent
    And B's last document downloads whole, with the bytes B sent

  @needs:largeFiles
  Scenario: A big file downloads whole, with progress on the way
    When B sends a document of 70 MB
    Then A receives a document from B in the chat with B within 120 seconds
    And A sees download progress for B's last document
    And B's last document downloads whole, with the bytes B sent

  @needs:largeFiles @needs:photos
  Scenario: A big video uploads with progress and arrives whole
    When A sends a video of 70 MB to the chat with B
    Then A sees upload progress for A's last video
    And A's last video is marked sent within 180 seconds
    And B receives a video with the bytes A sent

  @needs:largeFiles @needs:files
  Scenario: A restart in the middle of an upload does not leave it stuck
    When A sends a document of 70 MB to the chat with B
    And A restarts the app while A's last document is uploading
    Then A's last document is marked sent or marked failed within 120 seconds
    And B has no more than one document from A

  @needs:secretMedia
  Scenario: A view-once photo is kept after the network destroys it
    When B sends a view-once photo
    Then A receives a view-once photo from B in the chat with B
    When A opens B's last view-once photo
    Then B sees B's last view-once photo opened within 15 seconds
    And B's last view-once photo stays in the chat with B, marked deleted within 60 seconds
    And B's last view-once photo downloads whole, with the bytes B sent
    When A restarts the app
    Then B's last view-once photo stays in the chat with B, marked deleted
