Feature: The account manager
  Settings' Accounts tab lists every account by its network. One user is one
  account: logging in again renews it, and one added twice by an app from
  before that shows its chats once.

  Scenario: Accounts lists A, and the menu has no accounts
    Given A is online
    Then the menu has "Accounts" and no account
    And Accounts lists A 1 time, connected
    And Accounts offers "Add account"

  @needs:loginQr
  Scenario: Logging in as somebody already here renews the account
    Given A is online
    When A chooses Add account under Accounts
    And A begins logging in by QR code
    Then A is shown a QR code within 60 seconds
    When A elsewhere approves the QR code
    Then a note says "This account was already added; its login was renewed."
    And the chat with B is in the list once
    And Accounts lists A 1 time, connected

  # The mock stands in for Google Messages beside the first network: Google's
  # own page is never opened.
  @shell:desktop @needs:besideGoogleMessages
  Scenario: Google Messages logs in with Google and an emoji on the phone
    Given A also has an account on Google Messages
    And A is online
    When A adds a Google Messages account
    Then A is asked to log in to Google in the window
    When A is through Google's page and the phone has not answered
    Then A is told to wait for the phone
    When the phone answers with "🦊"
    Then A is shown "🦊" to tap on the phone
    When A taps another emoji on the phone
    Then A is told that another emoji was tapped
    When A tries the Google Messages login again
    And the phone answers with "🐙"
    Then A is shown "🐙" to tap on the phone
    When A taps that emoji on the phone
    Then a note says "This account was already added; its login was renewed."

  Scenario: An account added twice shows its chats once until one is removed
    Given A was added twice
    And A is online
    Then the chat with B is in the list once
    And Accounts lists A 2 times, one of them "Added twice"
    When A removes the account that was added twice
    Then Accounts lists A 1 time, connected
    And the chat with B is in the list once
