@needs:news
Feature: Notifications of an app that stays connected
  A network that sends no pushes notifies all the same: the closed app
  keeps its connection, hears that something happened, and shows what is
  unread since it was last on screen. These steps ask the network what the
  Android app's service asks it.

  Background:
    Given A has a chat with B
    And A is online
    And A reads the chat with B
    And A closes the app, which stays connected

  Scenario: A message shows while the app is closed
    When B sends "closed 1"
    Then the closed app shows "closed 1" in the chat with B within 10 seconds
    When B sends "closed 2"
    Then the closed app shows "closed 2" in the chat with B within 10 seconds

  Scenario: What was unread before the app closed is not shown again
    Given A comes back to the app
    And B sends "seen on screen"
    And the chat with B shows 1 unread
    And 2 seconds pass
    When A closes the app, which stays connected
    Then the closed app shows nothing of the chat with B

  @needs:groups
  Scenario: A group's message shows while the app is closed
    Given A and B are in the group "Test group"
    When B sends "closed group" in the group "Test group"
    Then the closed app shows "closed group" in the group "Test group" within 10 seconds

  Scenario: A message sent while the connection was lost shows once it is back
    Given A loses its network
    And B sends "while cut"
    When A's network comes back
    Then the closed app shows "while cut" in the chat with B within 30 seconds

  Scenario: A message shows after the phone put the app to sleep
    Given the closed app sleeps for 60 seconds
    When B sends "after sleep"
    Then the closed app shows "after sleep" in the chat with B within 30 seconds

  Scenario: A chat read on the phone's screen no longer shows
    Given B sends "read later"
    And the closed app shows "read later" in the chat with B within 10 seconds
    When A reads the chat with B
    Then the closed app shows nothing of the chat with B
