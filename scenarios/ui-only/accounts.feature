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

  Scenario: An account added twice shows its chats once until one is removed
    Given A was added twice
    And A is online
    Then the chat with B is in the list once
    And Accounts lists A 2 times, one of them "Added twice"
    When A removes the account that was added twice
    Then Accounts lists A 1 time, connected
    And the chat with B is in the list once
