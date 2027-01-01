@shell:desktop @shell:web @needs:keyboard
Feature: Keyboard shortcuts
  The same on every network. Each has a setting of its own.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: Ctrl+K searches every chat, Alt and the arrows go through them
    When A presses "Control+k"
    And A types "Test gr" on the keyboard
    Then the chat list's search reads "Test gr"
    When A presses "Alt+ArrowDown"
    Then the group "Test group" is open

  @needs:search
  Scenario: Ctrl+F searches in the open chat
    Given A has the chat with B open
    When A presses "Control+f"
    And A types "found" on the keyboard
    Then the chat's search field reads "found"

  @needs:edit
  Scenario: Up edits the last message, from an empty field only
    Given A sends "the last of mine" to the chat with B
    And "the last of mine" is marked sent
    And A has the chat with B open
    When A presses "ArrowUp" in the message field
    Then the message field reads "the last of mine"

  Scenario: Ctrl+Up answers the message above
    Given B sends "answer by keys"
    And A has the chat with B open
    When A presses "Control+ArrowUp" in the message field
    Then the composer shows it is replying to B
    When A presses "Control+ArrowDown" in the message field
    Then the composer answers nothing

  Scenario: New keys for a shortcut, one that clashes, and the usual ones again
    When A presses "Control+/"
    And A gives the shortcut "Search all chats" the keys "Control+f"
    Then the shortcut "Search all chats" says "Ctrl+F is also for “Search in the chat”"
    When A gives the shortcut "Search all chats" the keys "Alt+q"
    And A closes the settings
    And A presses "Alt+q"
    And A types "Test gr" on the keyboard
    Then the chat list's search reads "Test gr"
    When A presses "Control+/"
    And A puts back the usual keys of "Search all chats"
    Then the shortcut "Search all chats" says "Ctrl+K"

  Scenario: A shortcut that is off does nothing
    When A presses "Control+/"
    And A turns the shortcut "Contacts" off
    And A closes the settings
    And A presses "Control+j"
    Then no dialog opens
