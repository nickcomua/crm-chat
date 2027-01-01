Feature: Restarting the app
  A restart keeps the account logged in, shows the chat list it had before
  it connects, and keeps unread counts, reads, and downloaded files.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: After a restart A is still logged in and the list shows at once
    When A restarts the app
    Then A is logged in
    And A's chat list lists the chat with B before A is connected
    And A's connection reports ready within 30 seconds

  Scenario: Unread counts outlast a restart
    Given A reads the chat with B
    And B sends 2 numbered messages "restart unread"
    And the chat with B shows 2 unread
    When A restarts the app
    Then the chat with B shows 2 unread
    And the preview of the chat with B reads "restart unread 2"

  Scenario: A chat read straight after a restart stays read
    Given A reads the chat with B
    And B sends "read after restart"
    And A sees "read after restart" from B in the chat with B
    When A restarts the app
    And A reads the chat with B before its history loads
    Then the chat with B shows 0 unread
    When A restarts the app
    Then the chat with B shows 0 unread

  @needs:secondSession
  Scenario: A chat read straight after a restart is read on the network
    Given A reads the chat with B
    And B sends "read after restart, elsewhere"
    And A sees "read after restart, elsewhere" from B in the chat with B
    When A restarts the app
    And A reads the chat with B before its history loads
    Then A elsewhere sees the chat with B read within 60 seconds

 
  Scenario: A file downloaded before a restart still opens as itself
    Given B sends a photo
    And B's last photo downloads whole, with the bytes B sent
    When A restarts the app
    Then B's last photo downloads whole, with the bytes B sent

  Scenario: Messages sent during the restart arrive
    Given A reads the chat with B
    When A restarts the app
    And B sends "during restart"
    Then A sees "during restart" from B in the chat with B within 30 seconds
    And the chat with B shows 1 unread
