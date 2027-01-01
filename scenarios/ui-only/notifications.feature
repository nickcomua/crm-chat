@shell:android @needs:push
Feature: Android notifications
  What only the phone shows: a notification opens its chat, and the app
  asks for permission to notify.

  Background:
    Given A has a chat with B
    And A is online
    And A's push address is registered
    And A reads the chat with B
    And A goes offline

  Scenario: Tapping a notification opens its chat
    Given B sends "tap me"
    And A has a notification for the chat with B
    When A taps the notification for the chat with B
    Then the app opens on the chat with B
    And "tap me" shows in the thread

  Scenario: A notification has Reply and Mark read
    Given B sends "actions"
    When A has a notification for the chat with B
    Then the notification for the chat with B offers Reply and Mark read
    And the notification for the chat with B is a conversation

  Scenario: The app asks for permission to notify at start
    Given the app has never been started
    When A starts the app
    Then Android asks for the notification permission

  Scenario: Without a distributor the app says so once
    Given no push distributor is installed
    When A starts the app twice
    Then A is told once that no push distributor is installed
