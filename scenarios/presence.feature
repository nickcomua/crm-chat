@needs:presence
Feature: Online status
  Whether the other side is online, both ways. A network
  may tell only an app on screen, from a moment after it shows (WhatsApp
  does), hence the pause.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: B coming online and going offline shows here
    Given A has the chat with B open
    And 3 seconds pass
    When B comes online
    Then A sees B online within 15 seconds
    When B goes offline
    Then A sees B offline within 60 seconds

  Scenario: A online shows to B
    Given B comes online
    And 3 seconds pass
    When A has the chat with B open
    Then B sees A online within 15 seconds
    When A goes offline
    Then B sees A offline within 60 seconds
