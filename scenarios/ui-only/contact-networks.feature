# Two networks in one app, B on both with one number
# (integration/ui/steps/sharing.mjs).
# Discord tells no numbers, so nothing makes the two one there.
@needs:matchContacts
Feature: One person on two networks
  Somebody who has the same number on two networks is one contact, until A
  says otherwise. Their profile on one leads to the other
  (docs/plans/contacts.md).

  Background:
    Given A has a chat with B
    And A also has a chat with B on another network
    And A is online

  Scenario: The profile leads to the other account
    Then the contact "B" has 2 accounts
    When A opens the contact "B"
    And A presses B's account on the contact page
    Then the profile of B shows
    When A presses the other account in the profile
    Then the profile of B shows on the other network

  Scenario: Taken apart, both are listed, each on its network
    When A disconnects an account from the contact "B"
    Then the Contacts list has "B" 2 times
    When A shows only the contacts of the other network
    Then the Contacts list has "B" 1 times
    When A restarts the app
    And A opens Contacts
    Then the Contacts list has "B" 2 times

  Scenario: One name for both chats
    When A names the contact "B" "Uncle Bob"
    Then the chats with B on both networks are listed as "Uncle Bob"

  Scenario: The photo of the account A chooses stands for them
    When A chooses the photo of the other network for the contact "B"
    And A restarts the app
    Then the photo of the other network is the one chosen for the contact "B"

  Scenario: The chosen photo is in the chat list and over the chat, not in the profile
    Given the chats with B show two photos
    When A chooses the photo of B's second account for the contact "B"
    Then the chats with B show the photo of the second account
    And the chat with B has that photo at its top
    And the profile of B has the network's own photo
