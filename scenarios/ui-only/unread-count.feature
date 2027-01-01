Feature: Unread messages the network does not count to the end
  Discord says of a server's channels only that something is unread, and of a
  chat with very many nobody counts them all. The row says so, and gives no
  number that would be too low.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: A count that stops says that there are more
    Given A has the chat with B open
    And B sends "read before"
    Then A sees "read before" in the open thread
    When A goes back to the chats
    And the network counts what is unread in the chat with B no further than 3
    And B sends 3 numbered messages "new"
    Then the chat with B shows 3 unread
    When B sends "one more"
    Then the row of the chat with B says "3+ unread"

  Scenario: Unread messages nobody counted say so in a word, until the chat is read
    Given A has the chat with B open
    And B sends "read before"
    Then A sees "read before" in the open thread
    When A goes back to the chats
    And the network counts what is unread in the chat with B no further than 0
    And B sends 2 numbered messages "new"
    Then the row of the chat with B says "Unread", without a number
    And the unread badge of the chat with B is "New"
    When A marks the chat with B read
    Then the chat with B has no unread mark

  # Discord names a chat's newest message and not its words: until they are
  # read, the row says what is known.
  @needs:forums
  Scenario: A server where something was written while the app was closed
    Given A and B are in the forum "Test forum"
    And B sends "read before" in the topic "Test topic" of the forum "Test forum"
    And A opens the forum "Test forum"
    And A opens the topic "Test topic"
    Then A sees "read before" in the open thread
    When A goes offline
    And the network counts what is unread in the group "Test forum" no further than 0
    And the network does not say what is written last in the group "Test forum"
    And B sends "while closed" in the topic "Test topic" of the forum "Test forum"
    And A starts the app
    Then the last line of the group "Test forum" is "Test topic · New messages"
    And the row of the group "Test forum" says "Unread", without a number
    And the unread badge of the group "Test forum" is "New"
    When the network says what is written last in the group "Test forum"
    Then the last line of the group "Test forum" is "Test topic · B: while closed"

  @needs:forums
  Scenario: A server that is read says where its newest message is
    Given A and B are in the forum "Test forum"
    And B sends "read before" in the topic "Test topic" of the forum "Test forum"
    And A opens the forum "Test forum"
    And A opens the topic "Test topic"
    Then A sees "read before" in the open thread
    When A goes offline
    And the network does not say what is written last in the group "Test forum"
    And A starts the app
    Then the last line of the group "Test forum" is "# Test topic"

  Scenario: A chat that is read has a line while its words are not known
    Given A has the chat with B open
    And B sends "read before"
    Then A sees "read before" in the open thread
    When A goes offline
    And the network does not say what is written last in the chat with B
    And A starts the app
    Then the last line of the chat with B is "Earlier messages"

  # Where the network says which message was read last and its ids are in
  # sending order. Elsewhere nobody knows where the unread ones begin, and
  # there is no line rather than one at the wrong place (unreadMark.test.ts).
  @only:discord @only:telegram
  Scenario: A chat whose count stops opens at its first unread message
    Given A has the chat with B open
    And B sends "read before"
    Then A sees "read before" in the open thread
    When A goes back to the chats
    And the network counts what is unread in the chat with B no further than 3
    And B sends 4 numbered messages "new"
    Then the row of the chat with B says "3+ unread"
    When A has the chat with B open
    Then the unread messages are marked above "new 1", at the end

  @needs:forums
  Scenario: A topic opens at its first unread message, after a restart
    Given A and B are in the forum "Test forum"
    When A opens the forum "Test forum"
    And A opens the topic "Test topic"
    And B sends "read before" in the topic "Test topic" of the forum "Test forum"
    Then A sees "read before" in the open thread
    When A goes back
    And the network counts what is unread in the group "Test forum" no further than 0
    And B sends "first here" in the topic "Test topic" of the forum "Test forum"
    And B sends "second here" in the topic "Test topic" of the forum "Test forum"
    And A restarts the app
    And A opens the forum "Test forum"
    Then the topic "Test topic" in the list says "Unread", without a number
    When A opens the topic "Test topic"
    Then the unread messages are marked above "first here", at the end
