Feature: What A finds again, and sets for itself
  Outside the chats: the messages that mention A and those A kept, how A is
  shown to others, a note on a person only A reads, and what each chat may
  tell of.

  Background:
    Given A is online

  @needs:mentions @needs:mentionsInbox
  Scenario: A finds who mentioned it, and takes the message off the list
    Given A and B are in the group "Test group"
    When B mentions A in the group "Test group" with "a word for A"
    Then "a word for A" is among the mentions of A
    When A takes "a word for A" off the mentions
    Then "a word for A" is not among the mentions of A

  @needs:keepMessages
  Scenario: A keeps a message to find it again
    Given A has a chat with B
    When B sends "keep this one"
    And A keeps the message "keep this one"
    Then "keep this one" is among what A kept
    When A keeps "keep this one" no longer
    Then "keep this one" is not among what A kept

  @needs:noticeLevels
  Scenario: A group tells only of mentions
    Given A and B are in the group "Test group"
    When A wants to hear of the group "Test group" only when mentioned
    Then the group "Test group" tells A only of mentions
    When A wants to hear of everything in the group "Test group"
    Then the group "Test group" tells A of everything

  @needs:mute @needs:muteFor
  Scenario: A chat is muted for an hour
    Given A has a chat with B
    When A mutes the chat with B for an hour
    Then the chat with B is muted
    When A unmutes the chat with B
    Then the chat with B is not muted

  @needs:ownStatus
  Scenario: A says how it is shown
    When A is to be shown as "busy" with the words "in a test"
    Then A's own status is "busy" with the words "in a test"
    When A is to be shown as "online" with the words ""
    Then A's own status is "online" with the words ""

  @needs:ownNote
  Scenario: A says a line of its own
    When A gives itself the note "by the sea"
    Then A's own note is "by the sea"
    When A gives itself the note ""
    Then A's own note is ""

  @needs:personNotes
  Scenario: A note on B stays with B
    Given A has a chat with B
    When A notes "met at the fair" on B
    Then A's note on B reads "met at the fair"
    When A notes "" on B
    Then A's note on B reads ""
    When A restarts the app
    Then A's note on B reads ""

  @needs:forums @needs:startThreads
  Scenario: A starts a thread in a topic
    Given A and B are in the forum "Test forum"
    When A starts the thread "Side talk" in the topic "Test topic" of the forum "Test forum" with "first words"
    Then the forum "Test forum" has the thread "Side talk"

  @needs:invites @needs:forums
  Scenario: B's invite says where it leads
    Given A and B are in the forum "Test forum"
    When A opens B's invite to the forum "Test forum"
    Then the invite leads to the forum "Test forum"

  @needs:forums @needs:ownNames
  Scenario: A goes by another name in one group
    Given A and B are in the forum "Test forum"
    When A goes by "A in tests" in the group "Test forum"
    Then A's name in the group "Test forum" is "A in tests"
    When A goes by "" in the group "Test forum"
    Then A's name in the group "Test forum" is ""

  @needs:groupEvents @needs:makeEvents @needs:groupModeration
  Scenario: A plans something with a group, and says whether it comes
    Given A and B are in the group "Test group"
    When A plans the event "Test supper" at "The old mill" in the group "Test group"
    Then the group "Test group" plans "Test supper" at "The old mill"
    And B finds "Test supper" among the plans of the group "Test group"
    When A comes to "Test supper" in the group "Test group"
    Then A is among those who come to "Test supper" in the group "Test group"
    When A does not come to "Test supper" in the group "Test group"
    Then A is not among those who come to "Test supper" in the group "Test group"
