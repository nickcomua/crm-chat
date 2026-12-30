# integration/ui/steps/me.mjs. A's four accounts are the mock's own.
Feature: A's own card, and several accounts on one network
  "Me" stands on top of Contacts, filled by itself from the accounts logged
  in here. A number or a username is copied with a tap, the card is given
  away as text, as a contact or as a file, with a choice of what goes in it.
  Never do two accounts look the same (docs/plans/own-accounts.md).

  Background:
    Given A has a chat with B
    And A has four accounts of A's own on the network
    And A is online

  Scenario: The card has every account, and each is told from the others
    When A opens A's own card
    Then the card has the usernames and numbers of all four accounts
    When A copies "@ann_reads_and_travels_far" from the card
    Then the clipboard has "@ann_reads_and_travels_far", and it is said

  Scenario: Only what is ticked is copied
    When A opens A's own card
    And A copies the card without "+1 555 0141"
    Then the text copied has "@ann" and not "+1 555 0141"

  @needs:contacts
  Scenario: The card goes into a chat as a contact, and the usernames as text
    When A opens A's own card
    And A names the card "Ann Example"
    And A sends the card to B
    Then B sees A's contact "Ann Example" with the number "+15550140"
    And B receives a message with "@ann_reads_and_travels_far"

  Scenario: Without a number the card goes as text
    When A opens A's own card
    And A sends the card to B without its numbers
    Then B receives a message with "@ann_reads_and_travels_far"

  Scenario: The card is saved as a contact file
    When A opens A's own card
    And A names the card "Ann Example"
    And A saves the card as a file
    Then the file has the name "Ann Example" and the number "+15550140"

  Scenario: A's own name and note are kept
    When A opens A's own card
    And A names the card "Ann Example"
    And A notes "The second is for the shop" on the card
    And A restarts the app
    And A opens A's own card
    Then the card is named "Ann Example" with the note "The second is for the shop"

  Scenario: A contact made of A's own accounts by an older app becomes the card
    Given an older app kept the contact "All of me" with two accounts of A's own, B, and the note "mine"
    When A opens A's own card
    Then the card is named "All of me" with the note "mine"
    # B, as each of A's four sees them.
    And the contact "All of me" has 4 accounts

  Scenario: The accounts are told apart where B's chats are picked
    When A looks for B among the chats to forward to
    Then each of B's rows says as whom A writes there
