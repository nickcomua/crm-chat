@needs:search
Feature: Searching messages
  A finds a message by its words in one chat or across all chats, and by
  who sent it.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: Finding a message in the chat
    Given B sends "needle 4711 in the chat"
    When A searches the chat with B for "needle 4711"
    Then the search finds 1 message
    And the search finds "needle 4711 in the chat" in the chat with B

  Scenario: Finding a message across all chats
    Given B sends "needle 4712 everywhere"
    When A searches all chats for "needle 4712"
    Then the search finds "needle 4712 everywhere" in the chat with B

  Scenario: Words nobody wrote find nothing
    When A searches all chats for "no such words 9b1e"
    Then the search finds 0 messages

  @needs:groups
  Scenario: Finding a member's messages in a group
    Given A and B are in the group "Test group"
    And B sends "marker 4713 from B" in the group "Test group"
    And A sends "marker 4713 from A" to the group "Test group"
    When A searches the group "Test group" for "marker 4713"
    Then the search finds 2 messages
    When A searches the group "Test group" for "marker 4713" from B
    Then the search finds 1 message
    And the search finds "marker 4713 from B" in the group "Test group"
    When A searches the group "Test group" for messages from B
    Then the newest message the search finds is "marker 4713 from B"

  @needs:searchFilters
  Scenario: Finding only messages of a kind, and only of some days
    Given B sends "needle 4715 https://telegram.org/faq"
    And B sends "needle 4715 plain"
    When A looks for "Links" with "needle 4715" in the chat with B
    Then A finds "needle 4715 https://telegram.org/faq" and not "needle 4715 plain"
    When A looks for "needle 4715" of before today in the chat with B
    Then A finds nothing

  @needs:publicPosts @needs:join
  Scenario: Finding posts of public channels, by a word and by a hashtag
    Given B posts "#telegram tips for everyone" in the channel "Test channel"
    When A looks for public posts with "telegram tips"
    Then A finds a public post with "telegram"
    When A looks for public posts with "#telegram"
    Then A finds a public post with "#telegram"

  @needs:jumpToDate
  Scenario: Going to a day in the calendar
    Given B sends "written today"
    When A goes to today in the calendar of the chat with B
    Then A is at the first message of today
