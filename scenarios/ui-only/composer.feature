Feature: The composer
  Sending keeps the message field focused and empty, on every shell.

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open

  Scenario: Enter sends, empties the field and keeps it focused
    When A types "by enter" and presses Enter
    Then the message field is empty
    And the message field has the focus
    And the message field still has the focus once "by enter" is marked sent

  @shell:desktop @shell:web
  Scenario: Typing goes to the message field without a click
    When A types "straightaway" with no field focused
    Then the message field reads "straightaway"

  @shell:desktop @shell:web @needs:search
  Scenario: Chat search opens with its field focused
    When A opens the open chat's search
    And A types "found" on the keyboard
    Then the chat's search field reads "found"

  Scenario: The Send button keeps the field focused
    When A types "by button" and presses Send
    Then the message field has the focus
    And "by button" is marked sent within 15 seconds

  @shell:android
  Scenario: On a phone the field stays focused after Send, keyboard up
    When A types "on the phone" and taps Send
    Then the message field still has the focus once "on the phone" is marked sent

  @needs:edit
  Scenario: Edit puts the text back in the composer, as markdown
    Given A sends "**bold** to edit" to the chat with B
    When A chooses Edit on "bold to edit"
    Then the message field reads "**bold** to edit"

  Scenario: Reply shows who is answered
    Given B sends "answer me"
    When A chooses Reply on "answer me"
    Then the composer shows it is replying to B
    And the message field has the focus

  @needs:edit
  Scenario: Leaving a chat in the middle of an edit keeps the chat's own draft
    Given A sends "sent already" to the chat with B
    When A chooses Edit on "sent already"
    And A opens the group "Test group"
    Then the chat with B has no draft
    When A opens the chat with B again
    Then the message field is empty

  @needs:edit
  Scenario: Choosing Edit puts the typing in the message field
    Given A sends "to change" to the chat with B
    When A chooses Edit on "to change"
    Then the message field has the focus

  @shell:android
  Scenario: Swiping a message to reply opens the keyboard
    Given B sends "swipe me"
    When A swipes left on "swipe me"
    Then the message field has the focus
    And the phone's keyboard is open
