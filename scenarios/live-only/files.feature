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
