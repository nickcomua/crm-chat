@needs:forward
Feature: Forwarding
  A forwarded message says where it came from.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: A forwards B's message back to B
    Given B sends "forward this"
    When A forwards "forward this" to the chat with B
    Then B receives "forward this" marked forwarded

  @needs:hideForwardSender
  Scenario: A forwards B's message without saying whose it was
    Given B sends "whose was this"
    When A forwards "whose was this" to the chat with B without its sender
    Then B receives "whose was this" not marked forwarded

  @needs:hideForwardCaption
  Scenario: A forwards B's photo without its caption
    Given B sends a photo with the caption "leave this out"
    When A forwards B's last photo to the chat with B without its caption
    Then B receives a photo without a caption within 60 seconds

  Scenario: A forwards B's message with a comment
    Given B sends "worth a comment"
    When A forwards "worth a comment" to the chat with B with the comment "my own words"
    Then B receives "my own words"
    And B receives "worth a comment" marked forwarded

  @needs:savedMessages
  Scenario: A forwards B's message to A's own notes
    Given B sends "keep this"
    When A forwards "keep this" to A's own notes
    Then A sees "keep this" from A in A's own notes
    And "keep this" in A's own notes shows it was forwarded from B

  @needs:savedMessages @needs:savedTopics
  Scenario: A's own notes are grouped by the chat they came from
    Given B sends "grouped note"
    When A forwards "grouped note" to A's own notes
    Then A's own notes list the chat with B as a source
    And the notes saved from the chat with B include "grouped note"

  # B forwards its own message from a group, not from its own notes:
  # Telegram puts no forward header on a message forwarded out of the
  # sender's own Saved Messages (TDLib `create_message_forward_info`).
  @needs:groups
  Scenario: B forwards a message to A
    Given A and B are in the group "Test group"
    And B sends "from the group" in the group "Test group"
    When B forwards "from the group" to the chat with A
    Then A sees "from the group" from B in the chat with B
    And "from the group" shows it was forwarded from B
