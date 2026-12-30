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
