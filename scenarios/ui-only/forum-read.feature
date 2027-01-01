@needs:forums
Feature: Reading a forum and its topics
  Telegram keeps how far a forum is read apart from how far each of its topics
  is. The row and the topics say the same all the same: what is read in one is
  read in the other, also in ghost mode, where nobody else is told.

  Background:
    Given A has a chat with B
    And A is online
    And A and B are in the forum "Test forum"

  Scenario: A topic that is read takes its messages off the forum's row
    Given B sends "topic one" in the topic "Test topic" of the forum "Test forum"
    And B sends "topic two" in the topic "Test topic" of the forum "Test forum"
    And B sends "general one" in the topic "General" of the forum "Test forum"
    And the group "Test forum" shows 3 unread
    When A opens the forum "Test forum"
    And A opens the topic "Test topic"
    Then A sees "topic two" in the open thread
    And the topic "Test topic" of the forum "Test forum" shows 0 unread
    And the topic "General" of the forum "Test forum" shows 1 unread
    And the group "Test forum" shows 1 unread
    When A restarts the app
    Then the group "Test forum" shows 1 unread
    When A opens the forum "Test forum"
    And A opens the topic "General"
    Then A sees "general one" in the open thread
    And the group "Test forum" shows 0 unread
    When A restarts the app
    Then the group "Test forum" shows 0 unread
    When B sends "since then" in the topic "Test topic" of the forum "Test forum"
    Then the group "Test forum" shows 1 unread
    And the topic "Test topic" of the forum "Test forum" shows 1 unread

  Scenario: The same in ghost mode
    Given A turns ghost mode on
    And B sends "topic one" in the topic "Test topic" of the forum "Test forum"
    And B sends "topic two" in the topic "Test topic" of the forum "Test forum"
    And B sends "general one" in the topic "General" of the forum "Test forum"
    And the group "Test forum" shows 3 unread
    When A opens the forum "Test forum"
    And A opens the topic "Test topic"
    Then A sees "topic two" in the open thread
    And the topic "Test topic" of the forum "Test forum" shows 0 unread
    And the topic "General" of the forum "Test forum" shows 1 unread
    And the group "Test forum" shows 1 unread
    When A restarts the app
    Then the group "Test forum" shows 1 unread
    And the topic "Test topic" of the forum "Test forum" shows 0 unread
    When B sends "since then" in the topic "Test topic" of the forum "Test forum"
    Then the group "Test forum" shows 2 unread
    And the topic "Test topic" of the forum "Test forum" shows 1 unread

  Scenario: "Mark as read" on the forum reads every topic, and stays
    Given B sends "topic one" in the topic "Test topic" of the forum "Test forum"
    And B sends "general one" in the topic "General" of the forum "Test forum"
    And the group "Test forum" shows 2 unread
    When A marks the group "Test forum" read
    Then the group "Test forum" shows 0 unread
    When A opens the forum "Test forum"
    Then no topic in the list is unread
    When A restarts the app
    Then the group "Test forum" shows 0 unread
    When A opens the forum "Test forum"
    Then no topic in the list is unread
    When B sends "since then" in the topic "General" of the forum "Test forum"
    Then the group "Test forum" shows 1 unread
    And the topic "General" of the forum "Test forum" shows 1 unread

  Scenario: "Mark as read" on a topic reads that topic alone
    Given B sends "topic one" in the topic "Test topic" of the forum "Test forum"
    And B sends "general one" in the topic "General" of the forum "Test forum"
    And the group "Test forum" shows 2 unread
    When A marks the topic "Test topic" of the forum "Test forum" read in the list
    Then the topic "Test topic" of the forum "Test forum" shows 0 unread
    And the topic "General" of the forum "Test forum" shows 1 unread
    And the group "Test forum" shows 1 unread
    When A restarts the app
    Then the group "Test forum" shows 1 unread
    And the topic "Test topic" of the forum "Test forum" shows 0 unread

  Scenario: "Mark as read" on a topic in ghost mode reads that topic alone
    Given A turns ghost mode on
    And B sends "topic one" in the topic "Test topic" of the forum "Test forum"
    And B sends "general one" in the topic "General" of the forum "Test forum"
    And the group "Test forum" shows 2 unread
    When A marks the topic "Test topic" of the forum "Test forum" read in the list
    Then the topic "Test topic" of the forum "Test forum" shows 0 unread
    And the group "Test forum" shows 1 unread
    When A restarts the app
    Then the group "Test forum" shows 1 unread
    And the topic "Test topic" of the forum "Test forum" shows 0 unread

  Scenario: What comes to the open topic is read as it comes
    Given A opens the forum "Test forum"
    And A opens the topic "Test topic"
    When B sends "while looking" in the topic "Test topic" of the forum "Test forum"
    Then A sees "while looking" in the open thread
    And the topic "Test topic" of the forum "Test forum" shows 0 unread
    And the group "Test forum" shows 0 unread

  Scenario: What comes to the open topic is read in ghost mode too
    Given A turns ghost mode on
    And A opens the forum "Test forum"
    And A opens the topic "Test topic"
    When B sends "while looking" in the topic "Test topic" of the forum "Test forum"
    Then A sees "while looking" in the open thread
    And the topic "Test topic" of the forum "Test forum" shows 0 unread
    And the group "Test forum" shows 0 unread

  @only:telegram
  Scenario: A muted forum's topics are as quiet as its row
    Given A mutes the group "Test forum"
    And B sends "quiet" in the topic "Test topic" of the forum "Test forum"
    Then the unread mark of the group "Test forum" is grey
    And the unread mark of the topic "Test topic" in the forum "Test forum" is grey

  @needs:scriptedPage
  Scenario: A topic read in ghost mode is in no notification any more
    Given A uses the phone's app
    And A turns ghost mode on
    And B sends "seen already" in the topic "Test topic" of the forum "Test forum"
    And B sends "not seen yet" in the topic "General" of the forum "Test forum"
    When A opens the forum "Test forum"
    And A opens the topic "Test topic"
    Then A sees "seen already" in the open thread
    And the phone notifies of "not seen yet" from the group "Test forum" alone
