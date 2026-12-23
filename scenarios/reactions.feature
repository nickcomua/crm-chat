Feature: Reactions
  An emoji reaction goes both ways and can be taken back, both ways.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: A reacts to B's message, then takes it back
    Given B sends "react here"
    When A reacts "👍" to "react here"
    Then "react here" shows the reaction "👍" from A
    And B sees the reaction "👍" from A on "react here"
    When A takes back the reaction "👍" on "react here"
    Then "react here" shows no reactions
    And B sees no reaction from A on "react here"

  # One that no app offers first: 👍 and ❤️ prove nothing of the others.
  @needs:anyReaction
  Scenario: A reacts with an emoji that is not among the usual ones
    Given B sends "react oddly"
    When A reacts "🦔" to "react oddly"
    Then "react oddly" shows the reaction "🦔" from A
    And B sees the reaction "🦔" from A on "react oddly"

  Scenario: B reacts to A's message, then takes it back
    Given A sends "react there" to the chat with B
    When B reacts "❤️" to "react there"
    Then "react there" shows the reaction "❤️" from B within 10 seconds
    When B takes back the reaction "❤️" on "react there"
    Then "react there" shows no reactions within 10 seconds

  Scenario: Both react to the same message
    Given B sends "react both"
    When A reacts "👍" to "react both"
    And B reacts "👍" to "react both"
    Then "react both" shows the reaction "👍" from A
    And "react both" shows the reaction "👍" from B

  @needs:secondSession
  Scenario: A reaction A makes on another device shows here
    Given B sends "react elsewhere"
    When A elsewhere reacts "🔥" to "react elsewhere"
    Then "react elsewhere" shows the reaction "🔥" from A within 15 seconds
