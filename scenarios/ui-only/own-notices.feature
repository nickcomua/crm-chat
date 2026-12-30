@needs:ownAccounts
Feature: One desktop notification for a chat of several own accounts
  A message in a group two of one's own accounts are in comes to both, one
  maybe minutes after the other (docs/plans/own-accounts.md).

  Background:
    Given B's account is A's own, too
    And A is online

  Scenario: The second account's copy, minutes later, tells nothing anew
    Given the other account is offline
    When C writes "for all of us" in the group both accounts are in
    Then the desktop shows "for all of us" once
    When the other account is back
    Then the desktop shows "for all of us" once
    And the icon counts 1 message

  Scenario: What one own account writes to the other tells nothing
    When A sends "note to myself" to B as the first account
    Then the desktop shows no notification
    And the icon counts 0 messages

  @needs:talk @only:telegram @only:whatsapp
  Scenario: A stranger who wrote to two own accounts is two chats, and tells nothing
    Given the network tells whether A ever answered
    And A has people never answered put aside
    When C writes "hello you two" to both accounts
    Then C waits twice among the people not answered, each by the account
    And the desktop shows no notification
    And the icon counts 0 messages

  @needs:talk
  Scenario: The own accounts' chat is never among the people not answered
    Given the network tells whether A ever answered
    And A has people never answered put aside
    When A sends "note to myself" to B as the first account
    Then there is one row of the chat between the own accounts
    And no row of people not answered is in the chat list
    And the desktop shows no notification
