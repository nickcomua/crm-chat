@late
Feature: A chat's history
  The history comes newest page first and pages back without gaps or
  repeats; reading it back is not reading the chat.
  Late in a run, which has written a history to page back by then.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: The newest messages come oldest first
    When B sends 3 numbered messages "page"
    Then the last 3 messages of the chat with B are, oldest first:
      | from | text   |
      | B    | page 1 |
      | B    | page 2 |
      | B    | page 3 |

  Scenario: Older pages join up without gaps or repeats
    Given the chat with B has at least 3 pages of history
    When A pages the chat with B back 3 pages
    Then each older page of the chat with B ends just before the page after it
    And A has the same last 3 pages of the chat with B as B

  @needs:firstMessage @needs:ghost
  Scenario: Paging back to the first message reads nothing
    Given the chat with B has at least 3 pages of history
    And A turns ghost mode on
    And B sends "before paging"
    When A pages the chat with B back to its first message
    Then A has the same first message of the chat with B as B
    And B sees "before paging" unread
    # Opening the chat to page it takes its number off on this device alone
    # (ui-only/read-offline.feature): the network's comes with a restart.
    When A restarts the app
    Then the chat with B shows 1 unread
    And B sees "before paging" unread

  @needs:firstMessage
  Scenario: The whole history is kept once paged
    Given the chat with B has at least 3 pages of history
    And A pages the chat with B back to its first message
    When A restarts the app
    And A pages the chat with B back to its first message
    Then A has the same first message of the chat with B as B within 5 seconds

  @needs:firstMessage
  Scenario: Downloading every chat in the background moves on and stops
    When A turns the background download on
    Then the background download counts more downloaded chats within 180 seconds
    When A turns the background download off
    Then the background download makes no progress for 20 seconds
