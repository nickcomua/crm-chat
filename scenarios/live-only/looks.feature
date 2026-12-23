Feature: What a chat looks like, and a line of one's own, on the network itself
  The page's side is checked on the mock.

  Background:
    Given A has a chat with B
    And A is online

  @needs:chatThemes
  Scenario: A chat is given a theme, and its usual look again
    When A gives the chat with B its usual look
    And A gives the chat with B the network's first theme
    Then the chat with B has the network's first theme
    When A gives the chat with B its usual look
    Then the chat with B has its usual look

  @only:instagram @needs:ownNote
  Scenario: B reads A's note
    When A gives itself the note "by the sea"
    Then B reads A's note "by the sea" within 60 seconds
    When A gives itself the note ""
    Then A's own note is ""

  @needs:forward
  Scenario: A forwards B's photo
    Given B sends a photo
    When A forwards B's last photo to the chat with B
    Then B receives a photo within 60 seconds

  @only:instagram @needs:translate
  Scenario: A longer sentence of B's is translated
    When A translates B's words "Guten Morgen, ich habe heute sehr gut geschlafen und trinke jetzt einen Kaffee in der Küche." into English
    Then "Guten Morgen, ich habe heute sehr gut geschlafen und trinke jetzt einen Kaffee in der Küche." shows a translation containing "coffee"
