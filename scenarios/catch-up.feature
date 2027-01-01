Feature: Catching up after being offline
  What happened while A was offline (the app closed) is there once A is
  back: the messages in order, the unread counts, reads, edits and
  deletes made meanwhile, and the notifications.

  Background:
    Given A has a chat with B
    And A is online
    And A reads the chat with B

  Scenario: Messages sent while A was offline arrive, counted unread
    Given A goes offline
    And B sends 3 numbered messages "away"
    When A comes online
    Then the chat with B shows 3 unread within 15 seconds
    And the preview of the chat with B reads "away 3"
    And the last 3 messages of the chat with B are, oldest first:
      | from | text   |
      | B    | away 1 |
      | B    | away 2 |
      | B    | away 3 |

  # A network may name a forum's newest message without its words (Discord):
  # they are looked up, slowly, and nobody has to open the forum.
  @needs:forums
  Scenario: A forum's row says what was written in it while A was offline
    Given A and B are in the forum "Test forum"
    And A goes offline
    And B sends "written meanwhile" in the topic "Test topic" of the forum "Test forum"
    When A comes online
    Then the preview of the group "Test forum" reads "written meanwhile" within 30 seconds

  @needs:push
  Scenario: Messages sent while A was offline show in one notification
    Given A's push address is registered
    And A goes offline
    When B sends 3 numbered messages "away note"
    And A is woken by a push
    Then A has 1 notification
    And the notification for the chat with B shows, oldest first:
      | from | text        |
      | B    | away note 1 |
      | B    | away note 2 |
      | B    | away note 3 |

  @needs:secondSession
  Scenario: A chat read elsewhere while A was offline comes back read
    Given A goes offline
    And B sends "read while away"
    And A elsewhere reads the chat with B
    When A comes online
    Then the chat with B shows 0 unread within 15 seconds

  # What A reads is read at the network, not on this device only.
  Scenario: A chat A read stays read after a restart
    Given B sends 2 numbered messages "read for good"
    And the chat with B shows 2 unread within 15 seconds
    When A reads the chat with B
    Then the chat with B shows 0 unread within 15 seconds
    When A restarts the app
    Then the chat with B shows 0 unread within 15 seconds

  @needs:secondSession
  Scenario: A message A sent elsewhere while offline shows as A's own
    Given A goes offline
    And A elsewhere sends "sent while away" to the chat with B
    When A comes online
    Then A sees "sent while away" from A in the chat with B within 15 seconds
    And the chat with B shows 0 unread

  @needs:edit @needs:kept
  Scenario: An edit made while A was offline shows, the earlier text kept
    Given B sends "edit while away"
    And A sees "edit while away" from B in the chat with B
    And A goes offline
    And B edits "edit while away" to "edited while away"
    When A comes online
    Then "edit while away" now reads "edited while away", marked edited within 15 seconds
    And "edit while away" keeps its earlier text "edit while away"

  @needs:delete @needs:kept
  Scenario: A delete made while A was offline shows, the message kept
    Given B sends "delete while away"
    And A sees "delete while away" from B in the chat with B
    And A goes offline
    And B deletes "delete while away"
    When A comes online
    Then "delete while away" stays in the chat with B, marked deleted within 15 seconds

  @needs:groups
  Scenario: Group messages sent while A was offline arrive with their senders
    Given A and B are in the group "Test group"
    And A reads the group "Test group"
    And A goes offline
    And B sends 2 numbered messages "group away" in the group "Test group"
    When A comes online
    Then the group "Test group" shows 2 unread within 15 seconds
    And "group away 2" is from B

  Scenario: Reactions made while A was offline show
    Given A sends "react while away" to the chat with B
    And B receives "react while away"
    And A goes offline
    And B reacts "👍" to "react while away"
    When A comes online
    Then "react while away" shows the reaction "👍" from B within 15 seconds
