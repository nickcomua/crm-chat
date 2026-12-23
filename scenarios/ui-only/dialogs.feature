Feature: Polls, scheduling and channels as the page shows them

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open

  @needs:polls
  Scenario: A poll's look before and after voting, and Retract vote
    Given B sends a poll "Colour?" with the options "Red, Green, Blue" in the chat with B
    Then the poll shows its question, "Public poll", "No votes" and three options to tap
    And the poll's menu has no Retract vote
    When A votes "Green" in the poll "Colour?"
    Then each option shows its share, Green as A's vote, "1 vote"
    And the poll's menu offers Retract vote and no Edit

  @needs:polls
  Scenario: A quiz's menu has no Retract vote
    Given B sends a quiz "Sky?" with the options "Red, Blue", the right one "Blue", explained "Rayleigh scattering", in the chat with B
    When A votes "Red" in the poll "Sky?"
    Then the poll's menu has no Retract vote
    And the quiz says "Quiz"

  # Telegram's chat menu offers Create poll in groups and Saved Messages,
  # not in a private chat with a person.
  @needs:polls @needs:groups
  Scenario: The New poll dialog adds a field as the last option is typed
    Given A and B are in the group "Test group"
    And A has the group "Test group" open
    When A opens Create poll from the chat menu
    And A types the question and two options
    Then a third option field shows

  @needs:scheduled
  Scenario: Send's menu offers the sending options, and the picker says when
    When A types "options" and opens Send's menu with a right click
    Then the menu offers Send without sound and Schedule message
    When A chooses Schedule message
    Then the picker offers "Send today at HH:MM" or "Send tomorrow at HH:MM"
    When A picks the first time offered
    Then the picker closes and the message field is empty
    And the header shows Scheduled messages
    And the Scheduled messages list shows "options" with its time

  @needs:join @needs:publicChannels
  Scenario: A channel A is not in has Join in place of the message field
    Given A is not in the channel "Test channel"
    When A opens the link to the channel "Test channel"
    Then the page shows Join channel and no message field
    When A joins the channel "Test channel"
    Then the page says "Only admins can write here"

  @needs:forums
  Scenario: A forum opens to its topics, and Back leaves step by step
    Given A and B are in the forum "Test forum"
    When A opens the forum "Test forum"
    Then the topic list shows, not messages, with a General topic
    When A opens the topic "Test topic"
    Then the header names the topic "Test topic"
    When A goes back
    Then the topic list shows
    When A goes back
    Then the chat list shows

  @needs:comments
  Scenario: A channel post says "Leave a comment", which opens its comments
    Given B posts "comment here" in the channel "Test channel"
    When A opens the channel "Test channel"
    Then under "comment here" it says "Leave a comment"
    When A chooses Leave a comment
    Then the comments open with the post on top
    When A goes back
    Then the channel shows "comment here" with "1 comment" once A has commented

  @needs:forward @needs:forwardOrigin
  Scenario: A forward from an account hidden in forwards says so
    Given A has a message forwarded from an account hidden in forwards
    When A opens its Forwarded from
    Then A is told "The account was hidden by the user"
    And the open chat stays open
