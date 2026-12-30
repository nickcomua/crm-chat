@needs:ownAccounts
Feature: The same chat in several accounts of one's own
  A person with two accounts on a network is in some chats twice. Such a group
  is one row with one number and one notification, written as the account
  chosen at the message field; two own accounts writing to each other are one
  chat with a choice of side (docs/plans/own-accounts.md).

  Background:
    Given B's account is A's own, too
    And A is online

  Scenario: A group both accounts are in is one row, with one number
    When C writes "for all of us" in the group both accounts are in
    Then there is one row of the group "Test group"
    And the group "Test group" shows 1 unread

  Scenario: Reading it reads it in both accounts, for the network too
    Given C writes "read me twice" in the group both accounts are in
    And the group "Test group" shows 1 unread
    When A reads the group "Test group"
    And A goes back to the chats
    Then the group "Test group" shows 0 unread
    And both accounts have read the group "Test group"

  Scenario: In ghost mode it is read here, and neither account tells it
    Given A turns ghost mode on
    And C writes "read quietly" in the group both accounts are in
    When A reads the group "Test group"
    And A goes back to the chats
    Then the group "Test group" shows 0 unread
    And neither account has told that it read the group "Test group"

  Scenario: The account chosen at the message field writes, and is kept
    Given A opens the group "Test group"
    When A chooses to write as the other account
    And A writes "from the other one" in the open chat
    Then the network has "from the other one" in the group "Test group" from B
    When A restarts the app
    And A opens the group "Test group"
    Then the open chat is written as the other account

  Scenario: A draft stays with the account it was written as
    Given A opens the group "Test group"
    And A types "half a thought"
    When A chooses to write as the other account
    Then the message field is empty
    When A chooses to write as the first account
    Then the message field has "half a thought"

  Scenario: What the other account wrote is on the own side, by its name
    Given A opens the group "Test group"
    And A chooses to write as the other account
    And A writes "mine as well" in the open chat
    When A chooses to write as the first account
    Then "mine as well" is on the own side, by the other account's name

  Scenario: Mute on the one row mutes both accounts
    When A mutes the row of the group "Test group"
    Then both accounts have muted the group "Test group"

  Scenario: Two own accounts are one chat with two sides, never unread
    Given A sends "note to myself" to B as the first account
    Then there is one row of the chat between the own accounts
    And the chat between the own accounts is not unread
    When A opens the chat between the own accounts
    And A chooses to write as the other account
    Then "note to myself" is on the other side

  Scenario: Leaving the group asks: this account, or all
    When A leaves the group "Test group" with all accounts
    Then neither account is in the group "Test group"

  Scenario: An account logged out does not hide the group
    When the first account is logged out by the network
    Then there is one row of the group "Test group"
    When A opens the group "Test group"
    Then the open chat is written as the other account

  @needs:groupRules
  Scenario: Where one account may not write, the other is chosen
    Given only B may write in the group both accounts are in
    When A opens the group "Test group"
    Then the open chat is written as the other account
    When A chooses to write as the first account
    Then the open chat takes no message

  @only:telegram @only:whatsapp
  Scenario: Somebody who writes to both accounts has a chat with each
    When C writes "hello you two" to both accounts
    Then C is in the chat list twice, each by the account

  @needs:forums
  Scenario: What the other account wrote in a topic is unread nowhere
    When B sends "from my other one" in the topic "Test topic" of the forum "Test forum"
    Then the group "Test forum" shows 0 unread
    When A opens the forum "Test forum"
    Then no topic in the list is unread
