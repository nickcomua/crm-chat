Feature: Replies
  A reply quotes the message it answers, both ways.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: A replies to B's message
    Given B sends "question from B"
    When A replies to "question from B" with "answer from A"
    Then "answer from A" quotes "question from B"
    And B receives "answer from A" as a reply to "question from B"

  Scenario: B replies to A's message
    Given A sends "question from A" to the chat with B
    When B replies to "question from A" with "answer from B"
    Then A sees "answer from B" from B in the chat with B
    And "answer from B" quotes "question from A"

  Scenario: A replies to its own message, just sent
    Given A sends "first thought" to the chat with B
    When A replies to "first thought" with "second thought"
    Then "second thought" quotes "first thought"
    And B receives "second thought" as a reply to "first thought"

  @needs:deleteForAll
  Scenario: A reply to a deleted message still says it was a reply
    Given A sends "soon deleted" to the chat with B
    And B replies to "soon deleted" with "reply to deleted"
    And A sees "reply to deleted" from B in the chat with B
    When A deletes "soon deleted" for everyone
    Then "reply to deleted" quotes a deleted message
