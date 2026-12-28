@needs:postStories
Feature: Who saw A's story
  A's own story says who saw it, and one for B alone is for B alone.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: A sees that B saw the story, and C never could
    When A puts up the story "for you" for B
    And B looks at A's story "for you"
    Then A reads that B saw A's story "for you"
    And C is not shown A's story "for you"

  Scenario: A sees what B gave the story
    When A puts up the story "a green heart, please" for B
    And B gives A's story "a green heart, please" the reaction "💚"
    Then A reads that B gave A's story "a green heart, please" the reaction "💚"
