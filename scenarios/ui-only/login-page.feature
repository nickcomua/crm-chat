Feature: The login page and staying logged in

  @needs:loginQr
  Scenario: The page never asks for API credentials
    Given A is logged out
    When A begins logging in by QR code
    Then the page shows a QR code that decodes to a login link
    And the page never asks for an API ID or hash

  @shell:web
  Scenario: The website keeps the account in its own file system, not IndexedDB
    Given A is online
    Then the account is stored in the page's private file system
    And the page does not use IndexedDB

  Scenario: A reload stays logged in
    Given A is online
    When A reloads the page
    Then the chat list shows within 15 seconds
    And no login page is shown

  Scenario: A 2FA account with no stored password says so
    Given A is logged out
    And A's account has a password
    When A begins logging in by QR code
    And A elsewhere approves the QR code
    Then the page asks for the 2FA password
