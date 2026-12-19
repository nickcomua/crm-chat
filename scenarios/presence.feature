@needs:presence
Feature: Online status
  Whether the other side is online, both ways.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: B coming online and going offline shows here
    When B comes online
    Then A sees B online within 15 seconds
    When B goes offline
    Then A sees B offline within 60 seconds

  Scenario: A online shows to B
    When A has the chat with B open
    Then B sees A online within 15 seconds
    When A goes offline
    Then B sees A offline within 60 seconds
