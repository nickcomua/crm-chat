Feature: Reminders and snoozed chats, kept on this device

  Background:
    Given A has a chat with B
    And A is online

  Scenario: A chat snoozed until a new message leaves the list and comes back with it
    Given B sends "before the snooze"
    And the preview of the chat with B reads "before the snooze"
    When A snoozes the chat with B until a new message
    Then the chat with B is not in the chat list
    When B sends "I am back"
    Then the chat with B is in the chat list again

  Scenario: A snoozed chat is listed, and can be brought back by hand
    When A snoozes the chat with B until a new message
    Then the chat with B is not in the chat list
    When A unsnoozes the chat with B from the list of snoozed chats
    Then the chat with B is in the chat list again

  Scenario: A chat snoozed for an hour comes back when the hour is over, also after a restart
    When A snoozes the chat with B for 1 hour
    Then the chat with B is not in the chat list
    When A restarts the app
    Then the chat with B is not in the chat list
    When 61 minutes pass for the app
    Then the chat with B is in the chat list again

  Scenario: A reminder of a message comes at its time, and opens the message
    Given B sends "remind me of this"
    And A has the chat with B open
    When A asks to be reminded of "remind me of this" in 1 hour
    Then no reminder has come
    When 61 minutes pass for the app
    Then a notification reminds A of "remind me of this" once
    And the chat list says a reminder is due
    When A opens the due reminder
    Then the message "remind me of this" shows highlighted after the reminder
    And no reminder is due any more

  Scenario: A reminder set before a restart still comes after it
    When A asks to be reminded of the chat with B in 1 hour
    And A restarts the app
    And 61 minutes pass for the app
    Then a notification reminds A of the chat with B once

  @needs:noSchedule
  Scenario: A text to send later goes at its time, on a network that cannot schedule
    When A writes "happy birthday" to B, to be sent in 1 hour
    Then the chat with B shows no message "happy birthday" yet
    When 61 minutes pass for the app
    Then B receives "happy birthday"

  @needs:noSchedule
  Scenario: A text whose time passed while the app was closed is not sent by itself
    When A writes "too late" to B, to be sent in 1 hour
    And 180 minutes pass for the app
    Then the chat list says a message was not sent
    When A sends the text that was not sent now
    Then B receives "too late"
