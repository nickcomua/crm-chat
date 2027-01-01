@needs:besideGoogleMessages
Feature: The contacts of the phone an account is on
  Google Messages runs on the phone and hands over its contacts. They come
  into this device's own once A turns that on for the account, change as they
  change on the phone, and go when it is turned off.

  Background:
    Given A has a chat with B
    And A also has an account on Google Messages
    And A is online

  Scenario: The phone's contacts come in, change with the phone, and go
    Given A's phone has the contacts "Ann Example" and "Zed Example"
    Then the Contacts panel lists none of them
    When A takes in the contacts of the phone
    Then the Contacts panel lists "Ann Example" and "Zed Example"
    When A's phone has the contacts "Ann Married" and "Zed Example"
    Then the open Contacts panel lists "Ann Married" and not "Ann Example"
    When A takes the contacts of the phone out again
    Then the Contacts panel lists none of them
