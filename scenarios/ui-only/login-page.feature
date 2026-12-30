Feature: The login page and staying logged in

  @needs:loginQr
  Scenario: The page never asks for API credentials
    Given A is logged out
    When A begins logging in by QR code
    Then the page shows a QR code that decodes to a login link
    And the page never asks for an API ID or hash

  # The app opens on the networks, whichever the first account is on.
  @shell:desktop @needs:loginQr
  Scenario: The first account can be on any network
    Given the mock network is Signal
    And A is logged out
    When A starts the app
    Then the page lists the networks to log in to, Telegram and "Signal" among them
    When A chooses Signal from the networks
    Then the page shows Signal's QR code
    When A goes back to the other networks
    Then the page lists the networks to log in to, Telegram and "Signal" among them
    When A chooses Signal from the networks
    Then the page shows Signal's QR code
    When A elsewhere approves the QR code
    Then A is logged in within 60 seconds
    And the chat with B is in the chat list

  # WhatsApp may be on this very phone, whose camera cannot scan its screen.
  @shell:desktop
  Scenario: WhatsApp is linked by a code typed on the phone
    Given the mock network is WhatsApp
    And A is logged out
    When A begins logging in with a code for its phone
    Then A is shown a code to type on its phone within 60 seconds
    When A types the code on its phone
    Then A is logged in within 60 seconds
    And the chat with B is in the chat list

  @needs:loginQr
  Scenario: A login leads back to the networks, and so does logging out
    Given A is logged out
    When A begins logging in by QR code
    Then A is shown a QR code within 60 seconds
    When A goes back to the other networks
    Then the page lists the networks to log in to, Telegram and "WhatsApp" among them
    When A begins logging in by QR code
    Then A is shown a QR code within 60 seconds
    When A elsewhere approves the QR code
    Then A is logged in within 60 seconds
    When A logs out
    Then the page lists the networks to log in to, Telegram and "WhatsApp" among them

  @shell:desktop @shell:web @needs:loginCode @needs:loginPassword @needs:keyboard
  Scenario: A logs in from the keyboard alone
    Given A is logged out
    And A's account has a password
    When A opens the phone number login
    And A presses Enter with no number
    Then the login says "Enter your phone number"
    When A types its number, code and password, each with Enter
    Then A is logged in within 60 seconds

  @needs:loginCode
  Scenario: A wrong number is put right after the code was sent
    Given A is logged out
    When A begins logging in with its phone number
    Then A is asked for a code within 30 seconds
    When A goes back to change its number
    Then A's number is still there to correct
    When A begins logging in with its phone number
    Then A is asked for a code within 30 seconds
    When A enters the code it was sent
    Then A is logged in within 30 seconds

  # What the network is given is asked of the mock, not read from the page.
  @needs:loginCode
  Scenario: A number of any country is typed or pasted as it is written
    Given A is logged out
    When A opens the phone number login
    And A chooses Vietnam from the countries by "viet"
    Then the login's country is Vietnam, with the code "+84"
    When A types the number "0912 345 678"
    Then the login says the number will be sent as "+84 912 345 678"
    When A types the number "+380 67 123 45 67"
    Then the login's country is Ukraine, with the code "+380"
    And the login says the number will be sent as "+380 67 123 4567"
    When A pastes the number "+39 06 1234 5678"
    Then the login's country is Italy, with the code "+39"
    And the login says the number will be sent as "+39 061 234 5678"
    When A pastes the number "0084 (0)912-345-678"
    Then the login's country is Vietnam, with the code "+84"
    And the network is given "+84912345678"

  @shell:desktop
  Scenario: WhatsApp takes a number of any country
    Given the mock network is WhatsApp
    And A is logged out
    When A opens WhatsApp's phone number login
    And A pastes the number "+7 (701) 234-56-78"
    Then the login's country is Kazakhstan, with the code "+7"
    And the network is given "+77012345678"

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

  @needs:loginQr @needs:loginPassword
  Scenario: A 2FA account with no stored password says so
    Given A is logged out
    And A's account has a password
    When A begins logging in by QR code
    And A elsewhere approves the QR code
    Then the page asks for the 2FA password
