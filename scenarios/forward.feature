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

  Scenario: B forwards a message to A
    Given B has "from B's notes" in its own notes
    When B forwards "from B's notes" to the chat with A
    Then A sees "from B's notes" from B in the chat with B
    And "from B's notes" shows it was forwarded from B
