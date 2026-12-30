# The mock knows whether A ever answered once it is told to
# (integration/ui/steps/quiet-chats.mjs, crates/mock-network/src/shown.rs).
@needs:talk
Feature: Chats nobody wrote in, and people never answered
  What a network writes by itself is no chat, and somebody A never answered
  waits in one quiet row, where A chose that; on Messenger and Instagram it
  is so from the start (docs/plans/quiet-chats.md). Neither has a number or
  notifies, nothing vanishes for good, and what is not known is shown.

  Background:
    Given A has a chat with B
    And A is online
    And the network tells whether A ever answered

  @needs:serviceLines
  Scenario: A chat with only the network's line is not in the list, and is found by a search
    When the network writes "You are now friends." in the chat with B by itself
    Then the chat with B goes from the chat list
    And no chat is unread
    And no row of people not answered is in the chat list
    And the chat with B is found by the search for "B"
    When A restarts the app
    Then the chat with B never shows in the chat list

  @needs:serviceLines
  Scenario: The first message brings the chat back
    Given A has people never answered left among the chats
    And the network writes "You are now friends." in the chat with B by itself
    And the chat with B goes from the chat list
    When B sends "a real word"
    Then the chat with B is in the chat list
    And the chat with B stays in the chat list
    And the chat with B shows 2 unread

  @needs:serviceLines
  Scenario: A line after real messages hides nothing, and is in no number
    Given A sends "we do talk" to the chat with B
    And B receives "we do talk"
    When the network writes "You are now friends." in the chat with B by itself
    Then the chat with B stays in the chat list
    And the chat with B shows 0 unread

  @needs:serviceLines
  Scenario: Where nobody knows whether more was said, the chat is shown
    Given the network does not tell whether A ever answered
    When the network writes "You are now friends." in the chat with B by itself
    Then the chat with B stays in the chat list

  @needs:serviceLines
  Scenario: Turned off, the chats are in the list again
    Given the network writes "You are now friends." in the chat with B by itself
    And the chat with B goes from the chat list
    When A turns the setting "Hide chats nobody wrote in" off
    Then the chat with B is in the chat list
    When A turns the setting "Hide chats nobody wrote in" on
    Then the chat with B goes from the chat list

  @only:messenger @only:instagram
  Scenario: On Messenger and Instagram people never answered are aside from the start
    Then people never answered are "put aside" on this network
    When B sends "hello stranger"
    Then the chat list says "Not answered yet · 1" in one quiet row
    And the chat with B is not in the chat list
    And no chat is unread

  @only:telegram @only:discord @only:linkedin @only:googlemessages
  Scenario: On other networks they are among the chats from the start
    Then people never answered are "left among the chats" on this network
    When B sends "hello there"
    Then the chat with B stays in the chat list
    And the chat with B shows 1 unread
    And no row of people not answered is in the chat list

  Scenario: Somebody never answered waits in the quiet row until A answers
    Given A has people never answered put aside
    When B sends "do you know me"
    Then the chat list says "Not answered yet · 1" in one quiet row
    And no chat is unread
    When A opens B from the people not answered
    And A sends "now I do" to the chat with B
    Then no row of people not answered is in the chat list
    And the chat with B is in the chat list
    When A restarts the app
    Then the chat with B stays in the chat list

  Scenario: Somebody never answered is shown in the chats for good
    Given A has people never answered put aside
    And B sends "a word"
    And the chat list says "Not answered yet · 1" in one quiet row
    When A shows B among the chats for good
    Then the chat with B is in the chat list
    And no row of people not answered is in the chat list
    When B sends "and another"
    Then the chat with B stays in the chat list
    And the chat with B shows 2 unread

  @needs:delete
  Scenario: A chat is deleted from the quiet row
    Given A has people never answered put aside
    And B sends "a word"
    And the chat list says "Not answered yet · 1" in one quiet row
    When A deletes the chat with B from the people not answered
    Then no row of people not answered is in the chat list

  Scenario: Somebody in A's contacts is no stranger
    Given A has people never answered put aside
    And A imports the contacts "Ann Example" with the number "+1 555 0177" and "Zed Example" with the number "+1 555 0178"
    And A connects B's account on the page of the contact "Ann Example"
    When B sends "it is me"
    Then the chat with B is listed as "Ann Example"
    And no row of people not answered is in the chat list

  Scenario: Shared posts alone are from a stranger, too
    Given A has people never answered put aside
    When B shares a post without a word
    Then the chat list says "Not answered yet · 1" in one quiet row
    And no chat is unread

  Scenario: Where nobody knows whether A answered, the chat is shown
    Given the network does not tell whether A ever answered
    And A has people never answered put aside
    When B sends "who knows"
    Then the chat with B stays in the chat list
    And the chat with B shows 1 unread

  Scenario: A shared post in a chat A answers counts, until A chooses otherwise
    Given A sends "we do talk" to the chat with B
    And the setting "Shared posts and stories don’t notify" is "off"
    When B shares a post without a word
    Then the chat with B shows 1 unread
    When A turns the setting "Shared posts and stories don’t notify" on
    Then the chat with B shows 0 unread
    And the chat with B stays in the chat list
    When B sends "and a word"
    Then the chat with B shows 2 unread

  Scenario: A row that is not from today says the day
    Given A sends "we do talk" to the chat with B
    When B sent "some time ago" 3 days ago
    Then the row of the chat with B says a day, not a time

  @shell:desktop @needs:serviceLines
  Scenario: The network's line notifies of nothing
    When the network writes "You are now friends." in the chat with B by itself
    Then the chat with B goes from the chat list
    And the desktop shows no notification of the chat with B
    And the icon counts 0 messages

  @shell:desktop
  Scenario: Somebody never answered notifies only once answered
    Given A has people never answered put aside
    When B sends "do you know me"
    Then the chat list says "Not answered yet · 1" in one quiet row
    And the desktop shows no notification of the chat with B
    And the icon counts 0 messages
    When A opens B from the people not answered
    And A sends "now I do" to the chat with B
    And A goes back to the chats
    And B sends "good"
    Then the desktop shows "good" from the chat with B
    And the icon counts 1 message

  @shell:desktop
  Scenario: Shared posts notify until A chooses otherwise
    Given A sends "we do talk" to the chat with B
    And A goes back to the chats
    When B shares a post without a word
    Then the desktop shows "Shared post" from the chat with B
    And the icon counts 1 message
    When A reads the chat with B
    And A goes back to the chats
    And A turns the setting "Shared posts and stories don’t notify" on
    And B shares a post without a word
    Then the desktop shows no notification of the chat with B
    And the icon counts 0 messages
