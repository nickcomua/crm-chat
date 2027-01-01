Feature: Logging in and out
  An account is added by the network's own way of logging in: a QR code
  scanned on another device, a code and a password, or the network's own
  web page. Every way walks the same steps (begin, answer, done), and a
  wrong answer asks again.

  @needs:loginQr @needs:approveLogin @needs:secondSession
  Scenario: Logging in by a QR code approved on another device
    Given A is logged out
    And B sends "while A was logged out"
    When A begins logging in by QR code
    Then A is shown a QR code within 60 seconds
    When A elsewhere approves the QR code
    Then A is logged in within 60 seconds
    And A's chat list lists the chat with B within 15 seconds
    And the preview of the chat with B is its newest message
    And A sees the newest messages of the chat with B within 10 seconds

  @needs:loginQr
  Scenario: A QR code nobody scans is replaced by a fresh one
    Given A is logged out
    When A begins logging in by QR code
    Then A is shown a QR code within 60 seconds
    And A is shown a different QR code within 60 seconds

  # Typed on the phone, it links this device as the QR code does.
  @needs:loginPairCode @needs:loginPhone
  Scenario: A code to type on the phone, in place of a QR code
    Given A is logged out
    When A begins logging in with a code for its phone
    Then A is shown a code to type on its phone within 60 seconds

  @needs:loginCode @needs:loginPhone
  Scenario: Logging in by a code, with a wrong code first
    Given A is logged out
    When A begins logging in with its phone number
    Then A is asked for a code within 30 seconds
    When A enters a wrong code
    Then A is asked for a code again, told it was wrong
    When A enters the code it was sent
    Then A is logged in within 30 seconds

  @needs:loginCode @needs:loginPassword @needs:loginPhone
  Scenario: Logging in by a code and a password, with a wrong password first
    Given A is logged out
    And A's account has a password
    When A begins logging in with its phone number
    And A enters the code it was sent
    Then A is asked for its password
    When A enters a wrong password
    Then A is asked for its password again, told it was wrong
    When A enters its password
    Then A is logged in within 30 seconds

  # An account with no login e-mail is asked for one, and its code goes there.
  @needs:loginCode @needs:loginEmail
  Scenario: Logging in by an e-mail address and the code sent to it
    Given A is logged out
    And A's account logs in by e-mail, with no address yet
    When A begins logging in with its phone number
    Then A is asked for its e-mail address within 30 seconds
    When A enters a wrong e-mail address
    Then A is asked for its e-mail address again, told it was wrong
    When A enters its e-mail address
    Then A is asked for the code sent to its e-mail address within 30 seconds
    When A enters a wrong code from its e-mail
    Then A is asked for the code sent to its e-mail address again, told it was wrong
    When A enters the code sent to its e-mail address
    Then A is logged in within 30 seconds

  @needs:loginWindow
  Scenario: Logging in through the network's web page
    Given A is logged out
    When A begins logging in through the network's web page
    Then A is asked to open the network's login page
    When the login page hands back A's session
    Then A is logged in within 30 seconds
    And A's chat list lists the chat with B within 15 seconds

  @needs:spareLogin
  Scenario: Logging out
    Given A is online
    When A logs out
    Then A is logged out
    And A has no notifications

  @needs:secondSession @needs:spareLogin
  Scenario: A session ended on another device says so
    Given A is online
    When A elsewhere ends A's session here
    Then A's connection reports logged out within 30 seconds
    And A has no notifications
