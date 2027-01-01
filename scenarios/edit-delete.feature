Feature: Editing and deleting messages
  Edits and deletes go both ways. What B edits or deletes, A keeps a copy
  of: the earlier text, and the deleted message marked deleted, its file
  too, also across a restart, until A forgets them.

  Background:
    Given A has a chat with B
    And A is online

  @needs:edit
  Scenario: A edits a message
    Given A sends "edit me" to the chat with B
    When A edits "edit me" to "edited by A"
    Then "edit me" now reads "edited by A", marked edited
    And B sees "edit me" edited to "edited by A" within 15 seconds

  @needs:edit @needs:kept
  Scenario: B edits a message, and A keeps the earlier text
    Given B sends "before edit"
    When B edits "before edit" to "after edit"
    Then "before edit" now reads "after edit", marked edited
    And "before edit" keeps its earlier text "before edit"

  @needs:edit @needs:formatting
  Scenario: An edit keeps the formatting
    Given A sends "**bold** first" to the chat with B
    When A edits "bold first" to "**bold** second"
    Then "bold first" now reads "bold second", marked edited
    And "bold first" shows "bold" as bold
    And B sees "bold" as bold in "bold second"

  @needs:editCaption @needs:photos
  Scenario: A photo gets a caption after it was sent
    Given A sends a photo to the chat with B
    When A edits A's last photo to "words for the photo"
    Then A's last photo has the caption "words for the photo"
    And B sees A's last photo edited to "words for the photo" within 15 seconds

  @needs:edit @needs:secondSession
  Scenario: An edit made on another device shows here
    Given A sends "edit elsewhere" to the chat with B
    When A elsewhere edits "edit elsewhere" to "edited elsewhere"
    Then "edit elsewhere" now reads "edited elsewhere", marked edited

  @needs:deleteForAll
  Scenario: A deletes a message for everyone
    Given A sends "delete me" to the chat with B
    When A deletes "delete me" for everyone
    Then "delete me" is gone from the chat with B
    And B no longer has "delete me" within 15 seconds

  @needs:delete @needs:kept
  Scenario: B deletes a message, and A keeps it marked deleted
    Given B sends "B deletes this"
    And A sees "B deletes this" from B in the chat with B
    When B deletes "B deletes this"
    Then "B deletes this" stays in the chat with B, marked deleted within 15 seconds

  @needs:delete @needs:kept
  Scenario: A deleted photo keeps its picture
    Given B sends a photo
    And B's last photo downloads whole, with the bytes B sent
    When B deletes B's last photo
    Then B's last photo stays in the chat with B, marked deleted
    And B's last photo downloads whole, with the bytes B sent

  @needs:delete @needs:kept
  Scenario: A message seen before a restart and deleted after it is kept
    Given B sends "seen then deleted"
    And A sees "seen then deleted" from B in the chat with B
    When A restarts the app
    And B deletes "seen then deleted"
    Then "seen then deleted" stays in the chat with B, marked deleted

  @needs:delete @needs:kept
  Scenario: Forgetting the kept deleted messages
    Given B sends "to forget"
    And A sees "to forget" from B in the chat with B
    And B deletes "to forget"
    And "to forget" stays in the chat with B, marked deleted
    When A forgets the deleted messages of the chat with B
    Then "to forget" is gone from the chat with B

  @needs:delete @needs:secondSession
  Scenario: A delete made on another device shows here
    Given A sends "delete elsewhere" to the chat with B
    When A elsewhere deletes "delete elsewhere" for everyone
    Then "delete elsewhere" is gone from the chat with B within 15 seconds
