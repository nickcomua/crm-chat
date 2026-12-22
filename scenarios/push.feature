@needs:push
Feature: Push
  While A is offline (the app closed), the network pushes to A's push
  address, and the push alone wakes A. The address outlasts a restart, an
  address given while offline is not lost, and a logged-out account shows
  nothing.

  Background:
    Given A has a chat with B
    And A is online
    And A's push address is registered
    And A reads the chat with B

  Scenario: A message to an offline A is pushed within 10 seconds
    Given A goes offline
    When B sends "push 1"
    Then A gets a push within 10 seconds
    And A has a notification for the chat with B

  @needs:pushContent
  Scenario: The push alone is enough to show the message
    Given A goes offline
    When B sends "push 2"
    Then A gets a push within 10 seconds
    And the push alone shows a notification for the chat with B
    And the notification for the chat with B shows, oldest first:
      | from | text   |
      | B    | push 2 |

  @needs:groups
  Scenario: A group message is pushed too
    Given A and B are in the group "Test group"
    And A reads the group "Test group"
    And A goes offline
    When B sends "push group" in the group "Test group"
    Then A gets a push within 10 seconds
    And A has a notification for the group "Test group"

  # Telegram holds a push back for some 8 seconds after A was last there.
  Scenario: The push address outlasts a restart
    Given A restarts the app
    And A goes offline
    When B sends "push after restart"
    Then A gets a push within 20 seconds

  Scenario: An address given while offline is registered once A is online
    Given A goes offline
    When A is given a new push address
    And A comes online
    And A goes offline
    And B sends "push new address"
    Then A gets a push at the new address within 10 seconds

  @needs:spareLogin
  Scenario: A logged-out account shows nothing
    Given A logs out
    When B sends "push logged out"
    Then A has no notifications
