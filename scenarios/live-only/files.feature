Feature: The files of one message, on the network itself
  On the mock every file is a message of its own.

  Background:
    Given A has a chat with B
    And A is online

  # The words belong to the message: they stay with whichever file is first.
  # Signal deletes the whole message, with all its files.
  @only:discord @needs:mixedFiles @needs:albums @needs:deleteForAll
  Scenario: One file of several is taken away
    When A sends a photo, a video and a document with the caption "three files" to the chat with B
    Then A and B have the photo, the video and the document of "three files"
    When A deletes A's last video for everyone
    Then A and B have the photo and the document of "three files"
    When A deletes A's last photo for everyone
    Then A and B have only the document of "three files"
    When A deletes "three files" for everyone
    Then "three files" is gone from the chat with B
    And B no longer has "three files" within 15 seconds

  # Signal's library says nothing while it uploads (media.feature asks for
  # the progress).
  @only:signal @needs:largeFiles
  Scenario: Files of 70 MB arrive whole both ways
    When B sends a document of 70 MB
    Then A receives a document from B in the chat with B within 180 seconds
    And B's last document downloads whole, with the bytes B sent
    When A sends a video of 70 MB to the chat with B
    Then A's last video is marked sent within 180 seconds
    And B receives a video with the bytes A sent
