Feature: Reporting spam
  A report cannot be taken back, so no real account makes one: what goes to
  the phone is crates/gmessages' own tests' (tests_spam.rs).

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open

  @needs:reportSpam
  Scenario: A chat is reported, held as spam, and let go again
    When A asks to report the chat, and does not
    Then the chat with B is in the chat list
    When A reports the chat as spam
    Then the chat with B is not in the chat list
    And A's spam names B
    When A says that B is no spam
    Then A's spam does not name B
    And the chat with B is in the chat list
    And B is not blocked

  @needs:reportSpam
  Scenario: A report the network refuses changes nothing
    Given the network refuses A's next report
    When A reports the chat as spam, which fails
    Then the chat with B is in the chat list
