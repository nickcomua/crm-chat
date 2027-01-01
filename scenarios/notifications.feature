@needs:push
Feature: Notifications
  One notification per chat with unread messages from others: titled by
  the chat, it shows the newest 5 of them, oldest first, each with its
  sender. It follows the chat: a new message joins it, an edit changes it,
  and it comes down once the chat is read, here or elsewhere, or its
  messages are deleted. Its Reply and Mark read act on the chat.

  Background:
    Given A has a chat with B
    And A is online
    And A's push address is registered
    And A reads the chat with B
    And A goes offline

  Scenario: A message shows as a notification for its chat
    When B sends "note 1"
    Then A gets a push within 10 seconds
    And A has a notification for the chat with B
    And A has 1 notification
    And the notification for the chat with B is titled "B"
    And the notification for the chat with B shows, oldest first:
      | from | text   |
      | B    | note 1 |

  Scenario: A second message joins the chat's notification
    Given B sends "join 1"
    And A has a notification for the chat with B
    When B sends "join 2"
    Then A gets a push within 10 seconds
    And A has 1 notification
    And the notification for the chat with B shows, oldest first:
      | from | text   |
      | B    | join 1 |
      | B    | join 2 |

  Scenario: The notification shows the newest 5 unread, oldest first
    When B sends 7 numbered messages "five"
    Then A has a notification for the chat with B
    And A has 1 notification
    And the notification for the chat with B shows 5 messages
    And the notification for the chat with B shows, oldest first:
      | from | text   |
      | B    | five 3 |
      | B    | five 4 |
      | B    | five 5 |
      | B    | five 6 |
      | B    | five 7 |

  Scenario: Messages already read are not shown again
    Given A comes online
    And B sends "already read"
    And A reads the chat with B
    And A goes offline
    When B sends "fresh"
    Then A has a notification for the chat with B
    And the notification for the chat with B shows, oldest first:
      | from | text  |
      | B    | fresh |

  @needs:groups
  Scenario: A group's notification is titled by the group and names each sender
    Given A and B are in the group "Test group"
    When B sends "group note 1" in the group "Test group"
    And B sends "group note 2" in the group "Test group"
    Then A has a notification for the group "Test group"
    And the notification for the group "Test group" is titled "Test group"
    And the notification for the group "Test group" shows, oldest first:
      | from | text         |
      | B    | group note 1 |
      | B    | group note 2 |

  @needs:groups
  Scenario: Two chats show two notifications
    Given A and B are in the group "Test group"
    When B sends "two chats 1"
    And B sends "two chats 2" in the group "Test group"
    Then A has a notification for the chat with B
    And A has a notification for the group "Test group"
    And A has 2 notifications

  Scenario: Reading the chat here takes its notification down
    Given B sends "read here"
    And A has a notification for the chat with B
    When A comes online
    And A reads the chat with B
    Then A has no notification for the chat with B within 5 seconds

  @needs:secondSession
  Scenario: Reading the chat on another device takes the notification down at the next wake
    Given B sends "read elsewhere"
    And A has a notification for the chat with B
    When A elsewhere reads the chat with B
    And A is woken by a push
    Then A has no notification for the chat with B

  @needs:secondSession @needs:readPush
  Scenario: Reading the chat on another device takes the notification down by itself
    Given B sends "read elsewhere, pushed"
    And A has a notification for the chat with B
    When A elsewhere reads the chat with B
    Then A gets a push within 10 seconds
    And A has no notification for the chat with B

  @needs:delete
  Scenario: Deleting the only unread message takes the notification down
    Given B sends "deleted note"
    And A has a notification for the chat with B
    When B deletes "deleted note"
    And A is woken by a push
    Then A has no notification for the chat with B

  @needs:delete
  Scenario: Deleting one of several messages takes it out of the notification
    Given B sends "keep note"
    And B sends "drop note"
    And A has a notification for the chat with B
    When B deletes "drop note"
    And A is woken by a push
    Then the notification for the chat with B shows, oldest first:
      | from | text      |
      | B    | keep note |

  @needs:edit
  Scenario: An edited message changes the notification
    Given B sends "typo note"
    And A has a notification for the chat with B
    When B edits "typo note" to "fixed note"
    And A is woken by a push
    Then the notification for the chat with B shows, oldest first:
      | from | text       |
      | B    | fixed note |

  Scenario: Replying from the notification reaches B and reads the chat
    Given B sends "reply to me"
    And A has a notification for the chat with B
    When A replies "replied from the notification" from the notification for the chat with B
    Then B receives "replied from the notification" within 15 seconds
    And A has no notification for the chat with B
    And the chat with B shows 0 unread

  Scenario: Marking the chat read from the notification
    Given B sends "mark me"
    And A has a notification for the chat with B
    When A marks the chat with B read from its notification
    Then A has no notification for the chat with B within 5 seconds
    And the chat with B shows 0 unread

  @needs:readReceipts
  Scenario: Marking the chat read from the notification tells B
    Given B sends "mark and tell"
    And A has a notification for the chat with B
    When A marks the chat with B read from its notification
    Then B sees "mark and tell" read within 15 seconds

  @needs:secondSession
  Scenario: A's own messages never notify
    When A elsewhere sends "my own" to the chat with B
    And A is woken by a push
    Then A has no notifications

  @needs:savedMessages @needs:secondSession
  Scenario: A's own notes never notify
    When A elsewhere sends "a note to self" to A's own notes
    And A is woken by a push
    Then A has no notification for A's own notes
