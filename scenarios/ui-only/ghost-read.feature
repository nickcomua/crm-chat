@needs:ghost
Feature: Reading in ghost mode
  Ghost mode hides the person from the others, not from themselves: a chat
  opened or marked read is read for them on every network, and stays so.
  Nobody else is told, and what comes later is unread again.

  Background:
    Given A has a chat with B
    And A is online
    And A turns ghost mode on

  Scenario: A chat opened in ghost mode is read, also after a restart
    Given B sends "opened quietly"
    And the chat with B shows 1 unread
    When A reads the chat with B
    And A goes back to the chats
    Then the chat with B shows 0 unread
    When A restarts the app
    Then the chat with B shows 0 unread
    When B sends "and one more"
    Then the chat with B shows 1 unread

  Scenario: Mark as read in ghost mode reads the chat, also after a restart
    Given B sends 3 numbered messages "waiting"
    And the chat with B shows 3 unread
    When A marks the chat with B read
    Then the chat with B shows 0 unread
    And no chat is unread
    When A restarts the app
    Then the chat with B shows 0 unread
    When B sends "since then"
    Then the chat with B shows 1 unread

  @needs:readReceipts
  Scenario: Mark as read in ghost mode tells nobody
    Given B sends "never seen"
    And the chat with B shows 1 unread
    When A marks the chat with B read
    Then the chat with B shows 0 unread
    And B sees "never seen" unread

  @needs:readReceipts
  Scenario: What was read quietly while the app was closed is not told later
    Given B sends "quiet one"
    When A reads the chat with B
    And A restarts the app
    Then the chat with B shows 0 unread
    And B sees "quiet one" unread

  Scenario: A new message that came while the app was closed is unread
    Given B sends "read quietly"
    When A reads the chat with B
    And A goes back to the chats
    Then the chat with B shows 0 unread
    When A goes offline
    And B sends "while closed"
    And A starts the app
    Then the chat with B shows 1 unread

  @needs:markUnread
  Scenario: A mark made by hand goes in ghost mode too
    Given A marks the chat with B unread
    And the chat with B is marked unread
    When A marks the chat with B read
    Then the chat with B is not marked unread
    When A marks the chat with B unread
    And A reads the chat with B
    And A goes back to the chats
    Then the chat with B is not marked unread

  @needs:forums
  Scenario: Mark as read on a server or forum reads all of it
    Given A and B are in the forum "Test forum"
    And B sends "in the first" in the topic "Test topic" of the forum "Test forum"
    And B sends "in the second" in the topic "General" of the forum "Test forum"
    And the group "Test forum" shows 2 unread
    When A marks the group "Test forum" read
    Then the group "Test forum" shows 0 unread
    When A opens the forum "Test forum"
    Then no topic in the list is unread
    When A restarts the app
    Then the group "Test forum" shows 0 unread
    When B sends "later on" in the topic "Test topic" of the forum "Test forum"
    Then the group "Test forum" shows 1 unread

  @needs:forums
  Scenario: A topic opened in ghost mode is read, and its forum with it
    Given A and B are in the forum "Test forum"
    And B sends "only here" in the topic "Test topic" of the forum "Test forum"
    When A opens the forum "Test forum"
    And A opens the topic "Test topic"
    Then A sees "only here" in the open thread
    When A goes back
    Then no topic in the list is unread
    And the group "Test forum" shows 0 unread
    When A restarts the app
    Then the group "Test forum" shows 0 unread

  @needs:forums
  Scenario: Mark as read on a server without ghost mode reads all of it
    Given A and B are in the forum "Test forum"
    And A turns ghost mode off
    And B sends "in the first" in the topic "Test topic" of the forum "Test forum"
    And B sends "in the second" in the topic "General" of the forum "Test forum"
    When A marks the group "Test forum" read
    Then the group "Test forum" shows 0 unread
    When A opens the forum "Test forum"
    Then no topic in the list is unread

  @only:telegram @only:whatsapp
  Scenario: That a chat is read on this device only is said once
    Given B sends "first of them"
    And the chat with B shows 1 unread
    When A marks the chat with B read
    Then the page says once that it is read on this device only
    When B sends "second of them"
    And the chat with B shows 1 unread
    And A marks the chat with B read
    Then the page does not say that it is read on this device only

  @needs:scriptedPage
  Scenario: Mark as read on a notification in ghost mode reads the chat too
    Given A uses the phone's app
    And B sends 2 numbered messages "on the lock screen"
    And the chat with B shows 2 unread
    When A marks the chat with B read from its notification in the app
    Then the chat with B shows 0 unread
    When A restarts the app
    Then the chat with B shows 0 unread
    When B sends "since the notification"
    Then the chat with B shows 1 unread

  @needs:readReceipts @needs:scriptedPage
  Scenario: Mark as read on a notification in ghost mode tells nobody
    Given A uses the phone's app
    And B sends "on the lock screen"
    And the chat with B shows 1 unread
    When A marks the chat with B read from its notification in the app
    Then the chat with B shows 0 unread
    And B sees "on the lock screen" unread

  @needs:scriptedPage
  Scenario: What was read from a notification while the page was away is read when it is back
    Given A uses the phone's app
    And B sends "while it was away"
    And the chat with B shows 1 unread
    When the phone marks the chat with B read from its notification before the page starts
    Then the chat with B shows 0 unread

  @needs:scriptedPage
  Scenario: What was read in the app in ghost mode is in no notification of the phone
    Given A uses the phone's app
    And B sends "read in the app"
    And the chat with B shows 1 unread
    And the phone notifies of "read in the app" from the chat with B alone
    When A marks the chat with B read
    Then the chat with B shows 0 unread
    And the phone notifies of nothing from the chat with B
    When B sends "since then"
    Then the phone notifies of "since then" from the chat with B alone
