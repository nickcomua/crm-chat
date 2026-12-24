@needs:besideGoogleMessages
Feature: A phone with two SIM cards
  Google Messages runs on the phone, which may have several SIM cards. A chat
  goes by one of them; the page says which, and A may take another for that
  chat. What a message really goes by is crates/gmessages' own tests'
  (tests_sims.rs).

  Background:
    Given A has a chat with B
    And A also has an account on Google Messages
    And A is online

  Scenario: One SIM card is nothing to choose
    When A opens the Google Messages chat with B
    Then the message field offers "RCS message"
    And the chat names no SIM card

  Scenario: Another SIM card for one chat
    Given A's phone has the SIM cards "Blue" and "Red"
    When A opens the Google Messages chat with B
    Then the chat goes by the SIM card "Blue"
    When A takes the SIM card "Red" for the chat
    Then the chat goes by the SIM card "Red"
    And the message field offers "RCS message"

  Scenario: A SIM card without RCS sends no SMS unasked
    Given A's phone has the SIM cards "Blue" and "Red", and "Red" has no RCS
    When A opens the Google Messages chat with B
    And A takes the SIM card "Red" for the chat
    Then there is no message field, and the page says "Your carrier may charge for each message."
    When A takes the SIM card "Blue" for the chat
    Then the message field offers "RCS message"

  Scenario: The phone takes another SIM card while the chat is open
    Given A's phone has the SIM cards "Blue" and "Red"
    When A opens the Google Messages chat with B
    And A's phone takes the SIM card "Red" for the chat
    Then the chat goes by the SIM card "Red"
