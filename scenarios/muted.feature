@needs:mute
Feature: Muted chats
  A muted chat still counts its unread messages but never shows a
  notification, until it is unmuted. Muting is the network's, so it holds
  on A's other devices too. Whether a mention of A breaks the mute is
  left unasserted: networks differ (Telegram notifies mentions by default).

  Background:
    Given A has a chat with B
    And A is online
    And A reads the chat with B

  Scenario: Muting and unmuting a chat
    When A mutes the chat with B
    Then the chat with B is muted
    When A unmutes the chat with B
    Then the chat with B is not muted

  @needs:secondSession
  Scenario: Muting reaches A's other devices, both ways
    When A mutes the chat with B
    Then A elsewhere sees the chat with B muted
    When A elsewhere unmutes the chat with B
    Then the chat with B is not muted within 15 seconds

  Scenario: A muted chat still counts unread
    Given A mutes the chat with B
    When B sends "muted but counted"
    Then the chat with B shows 1 unread

  @needs:push
  Scenario: A muted chat never notifies
    Given A's push address is registered
    And A mutes the chat with B
    And A goes offline
    When B sends "muted 1"
    And B sends "muted 2"
    And A is woken by a push
    Then A has no notification for the chat with B
    When A comes online
    Then the chat with B shows 2 unread
    And A has no notification for the chat with B

  @needs:push @needs:groups
  Scenario: A muted group never notifies, while another chat does
    Given A and B are in the group "Test group"
    And A's push address is registered
    And A mutes the group "Test group"
    And A goes offline
    When B sends "muted group" in the group "Test group"
    And B sends "not muted"
    Then A has a notification for the chat with B
    And A has no notification for the group "Test group"
    And A has 1 notification

  @needs:push
  Scenario: An unmuted chat notifies again
    Given A's push address is registered
    And A mutes the chat with B
    And A unmutes the chat with B
    And A goes offline
    When B sends "unmuted"
    Then A has a notification for the chat with B

  @needs:push @needs:secondSession
  Scenario: A chat muted on another device does not notify here
    Given A's push address is registered
    And A elsewhere mutes the chat with B
    And the chat with B is muted
    And A goes offline
    When B sends "muted elsewhere"
    And A is woken by a push
    Then A has no notification for the chat with B
