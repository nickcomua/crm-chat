Feature: A heavy account
  Of a thousand chats and thousands of messages the page asks for and draws
  what the screen shows. The limits are counts, a few times what is needed:
  over one, the page does for every chat or message what it should do for
  those in view. `nix run .#perf-ui` measures the times.

  @shell:desktop
  Scenario: The page asks for what shows, not for every chat
    Given A has 3 accounts with 600 chats, some of 600 messages
    When A starts the app
    Then the chat list shows, with photos
    And the page asked the app for at most 80 files
    And the page called the app at most 200 times
    And the page holds at most 60 chat rows
    When A scrolls down the chat list
    Then the page holds at most 60 chat rows
    When A opens the chat titled "Long 1"
    And A scrolls back through it
    Then the page holds at most 80 messages
    And the page holds at most 2500 elements
