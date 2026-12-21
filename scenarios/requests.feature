@needs:requests @needs:thirdAccount
Feature: Message requests
  A message from someone A has no chat with waits among the requests,
  apart from the chat list, until A accepts it.

  Background:
    Given B is a stranger to A
    And A is online

  Scenario: A stranger's message waits as a request
    When B sends "may I write?"
    Then the chat with B is among A's message requests within 30 seconds
    And the chat with B is not in the chat list
    And B sees "may I write?" unread

  Scenario: Accepting a request moves the chat to the list
    Given B sends "accept me"
    And the chat with B is among A's message requests
    When A accepts the request from B
    Then the chat with B is in the chat list
    And the chat with B is not among A's message requests
    When A sends "accepted" to the chat with B
    Then B receives "accepted"

  Scenario: Declining a request takes it away
    Given B sends "decline me"
    And the chat with B is among A's message requests
    When A declines the request from B
    Then the chat with B is not among A's message requests
    And the chat with B is not in the chat list
