Feature: A contact, and the accounts that are them
  One contact has all accounts of a person: put together by hand from either
  side, by the same number, or from a possible match, and taken apart again.
  All of it stays on this device (docs/plans/contacts.md).

  Background:
    Given A has a chat with B
    And A is online

  Scenario: An account is connected on the contact's page, and that is undone
    Given A imports the contacts "Ann Example" with the number "+1 555 0177" and "Zed Example" with the number "+1 555 0178"
    When A connects B's account on the page of the contact "Ann Example"
    Then the contact "Ann Example" has B's account
    And the chat with B is listed as "Ann Example"
    When A disconnects B's account from the contact "Ann Example"
    Then the contact "Ann Example" has no account
    And the chat with B is listed as "B"

  Scenario: Connecting is undone at once
    Given A imports the contacts "Ann Example" with the number "+1 555 0177" and "Zed Example" with the number "+1 555 0178"
    When A connects B's account on the page of the contact "Ann Example"
    And A presses Undo
    Then the contact "Ann Example" has no account
    And the chat with B is listed as "B"

  Scenario: An account is connected from its profile, and stays so
    Given A imports the contacts "Ann Example" with the number "+1 555 0177" and "Zed Example" with the number "+1 555 0178"
    When A connects B to the contact "Zed Example" in the profile
    Then the chat with B is listed as "Zed Example"
    When A restarts the app
    Then the chat with B is listed as "Zed Example"
    And the contact "Zed Example" has B's account

  Scenario: A name of A's own shows in the chats, the network's own in the profile
    When A names the contact "B" "Uncle Bob"
    Then the chat with B is listed as "Uncle Bob"
    And a search in the chats for "Uncle Bob" finds the chat with B as "Uncle Bob"
    And a search in the chats for "B" finds the chat with B as "Uncle Bob"
    When A opens the contact "Uncle Bob"
    And A presses B's account on the contact page
    Then the profile of B shows

  # The quoted message is further back than what a chat opens with: only the
  # id that came with the quote says whose it is.
  @needs:groups
  Scenario: The name shows in a group: in its row, over a message and in a quote
    Given A names the contact "B" "Uncle Bob"
    And the chat with B is listed as "Uncle Bob"
    When B sends "early words" in the group "Test group"
    Then the preview of the group "Test group" reads "Uncle Bob: early words"
    When B sends 70 numbered messages "between" in the group "Test group"
    And B replies to "early words" in the group "Test group" with "still so"
    And A opens the group "Test group"
    Then the quote over "still so" is of "Uncle Bob"
    And "early words" is not among the messages loaded

  @needs:groups @needs:voice
  Scenario: The player names who sent a voice message by the contact's name
    Given A names the contact "B" "Uncle Bob"
    And the chat with B is listed as "Uncle Bob"
    And B sends a voice message in the group "Test group"
    When A opens the group "Test group"
    And A plays the first voice message
    Then the player says "Uncle Bob"

  @needs:groups @needs:typing
  Scenario: Who is typing in a group goes by the contact's name
    Given A names the contact "B" "Uncle Bob"
    And the chat with B is listed as "Uncle Bob"
    When B starts typing in the group "Test group"
    Then the chat list says "Uncle Bob is typing…" of the group "Test group"

  Scenario: The private note is kept
    When A notes "Likes ginger tea" about the contact "B"
    And A restarts the app
    Then the note about the contact "B" is "Likes ginger tea"

  # B's number is the network's: they are one by themselves, until A says no.
  @needs:matchContacts
  Scenario: Taken apart by hand, the same number does not connect them again
    Given A imports the contacts "B's card" with the number "+1 555 0102" and "Zed Example" with the number "+1 555 0178"
    And the contact "B's card" has B's account
    When A disconnects B's account from the contact "B's card"
    And A restarts the app
    Then the contact "B's card" has no account
    And the chat with B is listed as "B"

  # B's username is "b_mock", which is all these two have alike, and which
  # the network tells with the profile.
  @needs:people @needs:matchContacts
  Scenario: A possible match is offered, and connected
    Given A imports the contacts "B Mock" with the number "+1 555 0177" and "Zed Example" with the number "+1 555 0178"
    And A looks at the profile of B
    When A connects the possible match of "B" and "B Mock"
    Then the contact "B Mock" has B's account
    And Contacts says nothing of possible matches

  @needs:people @needs:matchContacts
  Scenario: Not the same person, and it is not asked again
    Given A imports the contacts "B Mock" with the number "+1 555 0177" and "Zed Example" with the number "+1 555 0178"
    And A looks at the profile of B
    When A says the possible match of "B" and "B Mock" is not the same person
    And A restarts the app
    And A looks at the profile of B
    Then Contacts says nothing of possible matches
    And the contact "B Mock" has no account

  Scenario: Deleting a contact leaves the chat
    Given A names the contact "B" "Uncle Bob"
    And the chat with B is listed as "Uncle Bob"
    When A deletes the contact "Uncle Bob"
    Then the chat with B is listed as "B"

  @needs:profile
  Scenario: The photos of the chat are on the contact's page
    Given B sends a photo
    When A opens the contact "B"
    Then the contact page shows 1 photo
    When A opens the first photo on the contact page
    Then the viewer shows over Contacts
    When A closes the viewer
    Then the page of the contact "B" shows

  @needs:groups @needs:related
  Scenario: The groups in common are on the contact's page
    Given A and B are in the group "Test group"
    When A opens the contact "B"
    Then the contact page lists the group "Test group"
    When A opens the group "Test group" on the contact page
    Then the group "Test group" is open, and Contacts is closed

  Scenario: Contacts go to a file and come back from it
    Given A names the contact "B" "Uncle Bob"
    And the chat with B is listed as "Uncle Bob"
    And A notes "Likes ginger tea" about the contact "Uncle Bob"
    When A saves the contacts to a file
    And A deletes the contact "Uncle Bob"
    Then the chat with B is listed as "B"
    When A imports the file the contacts were saved to
    Then the chat with B is listed as "Uncle Bob"
    And the note about the contact "Uncle Bob" is "Likes ginger tea"
