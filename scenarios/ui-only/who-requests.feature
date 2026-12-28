@needs:requests @needs:people @needs:thirdAccount
Feature: Who asks to write
  Someone unknown who writes can be looked at before A answers.

  Background:
    Given B is a stranger to A
    And A is online

  Scenario: The profile of someone among the message requests
    Given B sends "may I?"
    And the chat with B is among A's message requests
    When A presses C's name among the requests
    Then the profile of C shows
