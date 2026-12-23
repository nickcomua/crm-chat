Feature: The account's settings on its network
  Where A is logged in, what A says of itself, who may see it, and what A's
  chats take on this device. What could lock or log out an account (ending a
  login, a password, an e-mail) is not here: it runs only on the mock
  (ui-only/account-settings.feature). Every scenario puts back what was
  there.

  Background:
    Given A has a chat with B
    And A is online

  @needs:devices
  Scenario: This app is among A's devices
    Then A's devices list this app, and it cannot be ended

  @needs:ownDetails @needs:people
  Scenario: A changes A's name
    When A adds "Riverside" to A's name
    And A sends "it is me" to the chat with B
    Then B sees A by a name with "Riverside" within 90 seconds
    When A's old name is put back
    And A sends "me again" to the chat with B
    Then B sees A by a name without "Riverside" within 90 seconds

  @needs:ownDetails @needs:moreDetails
  Scenario: A changes A's birthday
    When A changes A's birthday to 29 February
    Then A's birthday is 29 February
    And A's old birthday is put back

  @needs:privacy @needs:ownBio @needs:people
  Scenario: A's bio is for those A lets see it
    Given A changes A's bio to "Only for some"
    And B sees the bio "Only for some" of A within 90 seconds
    When A lets nobody see A's bio
    Then B sees no bio of A within 90 seconds
    When A's old privacy is put back
    Then B sees the bio "Only for some" of A within 90 seconds
    And A's old bio is put back

  @needs:privacyNames @needs:ownBio @needs:people
  Scenario: Someone A names sees what nobody else does
    Given A changes A's bio to "Only for B"
    When A lets nobody see A's bio
    Then B sees no bio of A within 90 seconds
    When A always lets B see A's bio
    Then B sees the bio "Only for B" of A within 90 seconds
    And A's old privacy is put back
    And A's old bio is put back

  @needs:blockedList @needs:people
  Scenario: The blocked are listed and let go
    When A blocks B
    Then A's blocked people name B
    When A unblocks B from the list
    Then A's blocked people do not name B
    And B is not blocked

  @needs:storage
  Scenario: Files cleared from the device are loaded again
    Given B sends a photo
    And B's last photo downloads whole, with the bytes B sent
    When A clears the files of the chat with B
    Then the chat with B takes no space on A's device
    And B's last photo downloads whole, with the bytes B sent

  @needs:storage @needs:kept
  Scenario: Clearing keeps what is only here
    Given B sends a document
    And B's last document downloads whole, with the bytes B sent
    And B sends a photo
    And B's last photo downloads whole, with the bytes B sent
    When B deletes B's last photo
    Then B's last photo stays in the chat with B, marked deleted
    When A clears all files
    Then B's last photo downloads whole, with the bytes B sent

  @needs:accountPassword
  Scenario: A sees whether there is a password
    Then A is told whether A's account has a password
