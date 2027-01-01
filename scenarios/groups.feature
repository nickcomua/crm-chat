@needs:groups
Feature: Group chats
  In a group each message names its sender, unread counts as in a
  private chat, and a mention of A is marked.

  Background:
    Given A has a chat with B
    And A and B are in the group "Test group"
    And A is online
    And A reads the group "Test group"

  Scenario: A message in the group names its sender
    When B sends "group hello" in the group "Test group"
    Then A sees "group hello" from B in the group "Test group" within 10 seconds
    And "group hello" is from B
    And the preview of the group "Test group" reads "group hello"

  Scenario: A's message reaches B in the group
    When A sends "group from A" to the group "Test group"
    Then B receives "group from A" in the group "Test group"

  Scenario: Unread in a group counts and clears
    When B sends 3 numbered messages "group unread" in the group "Test group"
    Then the group "Test group" shows 3 unread
    And the chat with B shows 0 unread
    When A reads the group "Test group"
    Then the group "Test group" shows 0 unread

  @needs:secondSession
  Scenario: A group read on another device clears here
    Given B sends "group elsewhere" in the group "Test group"
    When A elsewhere reads the group "Test group"
    Then the group "Test group" shows 0 unread within 15 seconds

  Scenario: Replying in a group quotes the member's message
    Given B sends "group question" in the group "Test group"
    When A replies to "group question" with "group answer"
    Then "group answer" quotes "group question"
    And B receives "group answer" as a reply to "group question"

  @needs:mentions
  Scenario: A mention of A is marked
    When B mentions A in the group "Test group" with "look at this"
    Then the group "Test group" shows 1 unread
    And the group "Test group" shows an unread mention
    When A reads the group "Test group"
    Then the group "Test group" shows no unread mention

  @needs:groupAdmin
  Scenario: A makes a group with B, then leaves it
    When A makes a group "Made by A" with B
    Then the group "Made by A" is in the chat list
    When A sends "first in the new group" to the group "Made by A"
    Then B receives "first in the new group" in the group "Made by A"
    When A leaves the group "Made by A"
    Then the group "Made by A" is not in the chat list
