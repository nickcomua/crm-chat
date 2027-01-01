Feature: Reading one message after another, on the network itself
  The app marks every message it shows read each time one comes. WhatsApp
  took such a mark for the one before it, and told nobody (2026-12-24).

  Background:
    Given A has a chat with B
    And A is online

  @needs:readReceipts
  Scenario: Every message that comes while A has the chat open is read for B
    Given A has the chat with B open
    When B sends "open, the first"
    Then B sees "open, the first" read within 15 seconds
    When B sends "open, the second"
    Then B sees "open, the second" read within 15 seconds
    When B sends "open, the third"
    Then B sees "open, the third" read within 15 seconds
