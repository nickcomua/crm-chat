@needs:besideGoogleMessages
Feature: Messages through the phone's carrier
  Google Messages sends by RCS, over the internet, or by SMS and MMS through
  the phone's carrier, who may charge for each. SMS and MMS are off until A
  allows them, and a sender that takes no answers gets no composer at all.
  What is really refused, on every path, is crates/gmessages' own tests'
  (tests_carrier.rs); these are of what the page shows and offers.

  Background:
    Given A has a chat with B
    And A also has an account on Google Messages
    And A is online

  Scenario: The page says how a chat's messages go
    When A opens the Google Messages chat with B
    Then the message field offers "RCS message"
    When A allows SMS and MMS under Accounts
    And the Google Messages chat with B goes by SMS
    And A opens the Google Messages chat with B
    Then the message field offers "Text message"
    And the chat's row is marked "SMS"

  Scenario: SMS is off until A allows it
    Given the Google Messages chat with B goes by SMS
    When A opens the Google Messages chat with B
    Then there is no message field, and the page says "Your carrier may charge for each message."
    And SMS and MMS are not allowed
    When A presses "Allow SMS and MMS" in the chat
    Then the message field offers "Text message"
    And SMS and MMS are allowed
    When A writes "By the carrier" there
    Then B gets "By the carrier" as "Sms" on Google Messages

  Scenario: A chat turns to SMS while it is open
    When A opens the Google Messages chat with B
    And A writes "By the internet" there
    Then B gets "By the internet" as "Rcs" on Google Messages
    When the Google Messages chat with B goes by SMS
    Then there is no message field, and the page says "Your carrier may charge for each message."
    When A presses "Allow SMS and MMS" in the chat
    And A writes "By the carrier" there
    Then the page says "Sent as text message (SMS/MMS)" in the thread
    When the Google Messages chat with B goes by RCS
    Then the message field offers "RCS message"

  Scenario: The switch under Accounts turns it off again
    Given the Google Messages chat with B goes by SMS
    When A allows SMS and MMS under Accounts
    And A opens the Google Messages chat with B
    Then the message field offers "Text message"
    When A turns SMS and MMS off under Accounts
    And A opens the Google Messages chat with B
    Then there is no message field, and the page says "Your carrier may charge for each message."

  Scenario: A sender that takes no answers
    Given the Google Messages chat with B takes no answers
    When A opens the Google Messages chat with B
    Then there is no message field, and the page says "This sender takes no answers"
    And the chat offers no "Allow SMS and MMS"

  Scenario: RCS is off on the phone
    Given A opens the Google Messages chat with B
    When RCS is turned off on A's phone
    Then there is no message field, and the page says "RCS is off on your phone or not connected yet"
    When RCS is turned on on A's phone
    Then the message field offers "RCS message"

  Scenario: A lock where the phone says that a chat is encrypted
    When A opens the Google Messages chat with B
    Then the chat is not called encrypted
    When the Google Messages chat with B is encrypted from now on
    Then the chat is called encrypted
    When A allows SMS and MMS under Accounts
    And the Google Messages chat with B goes by SMS
    And A opens the Google Messages chat with B
    Then the chat is not called encrypted
