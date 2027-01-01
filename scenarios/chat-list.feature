Feature: The chat list
  A's chats, newest first, each with its last message, and where A put it:
  pinned, archived, marked unread. What A changes here is the network's
  too, so A's other devices see it.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: The chat list shows the chat's newest message
    When B sends "list 1"
    Then the preview of the chat with B reads "list 1"
    And the chat with B is first in the chat list

  @needs:groups
  Scenario: A message A sends moves its chat to the top
    Given A and B are in the group "Test group"
    When A sends "list 2" to the group "Test group"
    And B sends "list 3"
    Then the chat with B is first in the chat list
    When A sends "list 4" to the group "Test group"
    Then the group "Test group" is first in the chat list
    And the preview of the group "Test group" reads "list 4"

  @needs:groups
  Scenario: A group's row says who wrote its newest message
    Given A and B are in the group "Test group"
    When B sends "list 6" in the group "Test group"
    Then the preview of the group "Test group" reads "list 6"
    And the preview of the group "Test group" names B
    When A sends "list 7" to the group "Test group"
    Then the preview of the group "Test group" reads "list 7"
    And the preview of the group "Test group" names A

  @needs:search
  Scenario: Searching the chat list by name
    When A searches the chat list for B's name
    Then the search lists the chat with B

  @needs:pinChats
  Scenario: Pinning and unpinning a chat
    When A pins the chat with B
    Then the chat with B is pinned
    When A unpins the chat with B
    Then the chat with B is not pinned

  @needs:pinChats @needs:groups
  Scenario: A pinned chat stays above newer chats
    Given A and B are in the group "Test group"
    When A pins the chat with B
    And B sends "list 5" in the group "Test group"
    Then the chat with B is first in the chat list
    When A unpins the chat with B
    Then the group "Test group" is first in the chat list

  @needs:archive
  Scenario: Archiving and unarchiving a chat
    When A archives the chat with B
    Then the chat with B is archived
    When A unarchives the chat with B
    Then the chat with B is in the main list

  @needs:markUnread
  Scenario: Marking a read chat unread, then read again
    Given A reads the chat with B
    When A marks the chat with B unread
    Then the chat with B is marked unread
    When A reads the chat with B
    Then the chat with B is not marked unread
    And the chat with B shows 0 unread

  @needs:pinChats @needs:archive @needs:markUnread @needs:secondSession
  Scenario: Pinning, archiving and marking unread reach A's other devices
    When A pins the chat with B
    Then A elsewhere sees the chat with B pinned
    When A marks the chat with B unread
    Then A elsewhere sees the chat with B marked unread
    When A unpins the chat with B
    And A archives the chat with B
    Then A elsewhere sees the chat with B archived
    When A unarchives the chat with B
    And A reads the chat with B
    Then A elsewhere sees the chat with B in the main list
    And A elsewhere sees the chat with B not marked unread

  @needs:pinChats @needs:archive @needs:secondSession
  Scenario: Pinning and archiving on another device show here
    When A elsewhere pins the chat with B
    Then the chat with B is pinned
    When A elsewhere unpins the chat with B
    And A elsewhere archives the chat with B
    Then the chat with B is archived
    When A elsewhere unarchives the chat with B
    Then the chat with B is in the main list

  @needs:savedMessages
  Scenario: A's own notes are a chat in the list
    When A sends "note 1" to A's own notes
    Then A's own notes is in the chat list
    And the preview of A's own notes reads "note 1"
    And A's own notes shows 0 unread
