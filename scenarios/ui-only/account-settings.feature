Feature: Settings that can lock or log out an account
  Ending logins, the password, the e-mail addresses and passkeys, only ever
  on the mock. Each is asked twice, and a refusal changes nothing.

  Background:
    Given A has a chat with B
    And A is online

  @needs:devices
  Scenario: A logs out a lost device
    Given A is logged in on another device "Lost Phone"
    When A logs out the device "Lost Phone", saying yes only once
    Then A's devices name "Lost Phone"
    When A logs out the device "Lost Phone"
    Then A's devices do not name "Lost Phone"

  @needs:devices
  Scenario: A logs out all other devices
    When A logs out all other devices
    Then A's devices are only this app

  @needs:devices
  Scenario: The network does not let A end a device
    Given A is logged in on another device "Lost Phone"
    And the network refuses A's next device
    When A logs out the device "Lost Phone"
    Then the settings say the network said no
    And A's devices name "Lost Phone"

  @needs:ownUsername
  Scenario: A changes A's username, copies its link and gives it up
    When A changes A's username to "@river_side"
    Then A's username is "river_side"
    When A copies the link to A's username
    Then the link copied leads to "river_side"
    When A gives up A's username
    Then A has no username, and no link to one

  @needs:ownUsername
  Scenario: A username someone has is refused
    When A changes A's username to "b_mock"
    Then the settings say "Someone has this username already"
    And A's username is "a_mock"

  @needs:accountPassword
  Scenario: A sets, changes and turns off the password
    When A sets the password "river stones" with the recovery address "ann@example.org"
    Then the password is on, and its address waits for a code
    When A enters the recovery code "111111"
    Then the settings say "The code is wrong"
    When A enters the recovery code "246810"
    Then the password is on, and can be recovered
    When A changes the password from "wrong" to "old bridges"
    Then the settings say "The password is wrong"
    When A changes the password from "river stones" to "old bridges"
    And A turns the password "old bridges" off
    Then there is no password

  @needs:accountPassword
  Scenario: A forgotten password is replaced
    Given A has the password "river stones" and a recovery address
    When A forgot the password and sets "new garden" with the code "246810"
    And A turns the password "new garden" off
    Then there is no password

  @needs:accountPassword
  Scenario: A changes the login e-mail
    When A changes the login e-mail to "new@example.org" with the code "246810"
    Then the login e-mail reads "n***@example.org"

  @only:instagram @needs:privacy @needs:presence
  Scenario: The words in the header lead to turning online status on
    Given B comes online
    When A turns online status off
    Then the header says that online status is off
    And B does not see A online
    Given the network refuses A's next privacy
    When A turns online status on from the header
    Then the settings say the network said no
    And online status is still off
    When A turns online status on from the header
    Then A sees B online within 10 seconds
    And B sees A online within 10 seconds

  @needs:passkeys
  Scenario: A removes a passkey
    When A removes the passkey "Example Phone"
    Then A has no passkeys
