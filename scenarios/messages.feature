Feature: Sending and receiving messages
  Text goes both ways, live, in order, and reaches the other side once.

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open

  Scenario: A message from B shows live
    When B sends "hello from B"
    Then A sees "hello from B" from B in the chat with B within 5 seconds

  Scenario: A message from A reaches B
    When A sends "hello from A" to the chat with B
    Then A sees "hello from A" from A in the chat with B
    And B receives "hello from A" within 10 seconds
    And B has "hello from A" exactly once
    And A has "hello from A" exactly once in the chat with B

  Scenario: A sent message is there once after a restart, marked sent
    Given A sends "sent once" to the chat with B
    And "sent once" is marked sent within 10 seconds
    When A restarts the app
    Then "sent once" is marked sent
    And A has "sent once" exactly once in the chat with B

  Scenario: Several messages arrive in the order they were sent
    When B sends 3 numbered messages "order"
    Then the last 3 messages of the chat with B are, oldest first:
      | from | text    |
      | B    | order 1 |
      | B    | order 2 |
      | B    | order 3 |

  Scenario: Both sides writing at once keeps one order for both
    When B sends "both 1"
    And A sends "both 2" to the chat with B
    And B sends "both 3"
    Then the last 3 messages of the chat with B are, oldest first:
      | from | text   |
      | B    | both 1 |
      | A    | both 2 |
      | B    | both 3 |

  @needs:secondSession
  Scenario: A message A sends on another device shows here as A's own
    When A elsewhere sends "from elsewhere" to the chat with B
    Then A sees "from elsewhere" from A in the chat with B within 10 seconds
    And B receives "from elsewhere"

  Scenario: Emoji and other scripts arrive as they were sent
    When B sends "Привіт 👋🏽 مرحبا 🇺🇦"
    Then A sees "Привіт 👋🏽 مرحبا 🇺🇦" from B in the chat with B
    When A sends "日本語 ✅ 👨‍👩‍👧" to the chat with B
    Then B receives "日本語 ✅ 👨‍👩‍👧"

  @needs:formatting
  Scenario: Formatted text from B keeps its formatting
    When B sends "**bold** and plain 🎉"
    Then A sees "bold and plain 🎉" from B in the chat with B
    And "bold and plain 🎉" shows "bold" as bold
    And the preview of the chat with B reads "bold and plain 🎉"

  @needs:spoilers
  Scenario: A spoiler from B is hidden until it is tapped
    When B sends "plain and ||hidden|| 🎉"
    Then A sees "plain and hidden 🎉" from B in the chat with B
    And "plain and hidden 🎉" shows "hidden" as a spoiler

  @needs:formatting
  Scenario: Markdown A writes goes out formatted
    When A sends "**strong** words" to the chat with B
    Then B receives "strong words"
    And B sees "strong" as bold in "strong words"

  @needs:silent
  Scenario: Sending without sound
    When A sends "quiet one" to the chat with B without sound
    Then B receives "quiet one" sent without sound

  @needs:translate
  Scenario: Translating a message
    When B sends "Добрий ранок"
    And A translates "Добрий ранок" into English
    Then "Добрий ранок" shows a translation containing "morning"
