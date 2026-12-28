Feature: Moving around
  Back, swipes, "Show in chat", "Forwarded from" and "Go to first message"
  take A where they say, and close what covered the chat.

  Background:
    Given A has a chat with B
    And A is online

  @shell:android
  Scenario: The phone's Back closes the open chat, then leaves the app
    Given A has the chat with B open
    When A presses the phone's Back
    Then the chat list shows
    When A presses the phone's Back
    Then the app is left
    When A returns to the app
    Then the chat list shows

  Scenario: A line marks where the unread messages begin
    Given A has the chat with B open
    And B sends "read before"
    And "read before" shows in the thread
    When A goes back to the chats
    And B sends 3 numbered messages "new"
    Then the chat with B shows 3 unread
    When A has the chat with B open
    Then the unread messages are marked above "new 1", at the end
    When A sends "answered" to the chat with B
    Then no message is marked unread

  # More than a screen of them: the chat opens where they begin.
  Scenario: A chat with many unread messages opens where they begin
    Given A has the chat with B open
    And B sends "read before"
    And "read before" shows in the thread
    When A goes back to the chats
    And B sends 40 numbered messages "many"
    Then the chat with B shows 40 unread
    When A has the chat with B open
    Then the unread messages are marked above "many 1", in view

  # More than a page of history: the page around the last one read is loaded.
  Scenario: A chat with more unread messages than a page opens where they begin
    Given A has the chat with B open
    And B sends "read before"
    And "read before" shows in the thread
    When A goes back to the chats
    And B sends 130 numbered messages "lots"
    Then the chat with B shows 130 unread
    When A has the chat with B open
    Then the unread messages are marked above "lots 1", in view

  # The first loaded message lost its day as the page before it came, and all
  # below it went up by as much.
  Scenario: What A reads stays in place as older messages load
    Given the chat with B has at least 6 pages of history
    Then the messages A reads in the chat with B stay in place as 5 older pages load

  # The empty space kept for older messages went with the last of them.
  Scenario: What A reads stays in place as the chat's first message loads
    Given the chat with B has at least 1 pages of history
    Then the messages A reads in the chat with B stay in place as its first message loads

  # It stood blank there, and nothing older came until the next scroll.
  Scenario: A scroll back to where an older page was asked for shows messages
    Given the chat with B has at least 4 pages of history
    Then the messages of the chat with B show as A scrolls back to where an older page was asked for

  @shell:android
  Scenario: The phone's Back closes a profile, the chat staying open
    Given A has the chat with B open
    And A opens the profile of the chat with B
    When A presses the phone's Back
    Then the profile is closed
    And the chat with B is open

  @shell:web @shell:android
  Scenario: Swipes reply and go back
    Given A has the chat with B open
    And B sends "swipe me"
    When A swipes left on "swipe me"
    Then the composer shows it is replying to B
    When A swipes right on the chat
    Then the chat list shows

  @shell:desktop @shell:web @needs:wideScreen
  Scenario: A folder changes the list and leaves the open chat open
    Given A has the chat with B open
    When A chooses the folder "Groups"
    Then the chat with B is still open beside the list

  @shell:desktop @shell:web
  Scenario: The keyboard opens a chat from the list
    Given B sends "by keyboard"
    When A opens the chat with B with the Enter key
    Then the chat with B is open

  @shell:desktop @shell:web @needs:delete
  Scenario: A dialog takes the keyboard and gives it back
    Given A sends "not this one" to the chat with B
    And A has the chat with B open
    When A chooses Delete on "not this one"
    Then the Delete dialog has the focus
    And Tab stays in the dialog
    When A presses Escape
    Then the dialog is closed

  @shell:desktop @shell:web @needs:mute
  Scenario: The keyboard goes through a menu, which gives it back
    Given A has the chat with B open
    When A opens the chat's menu with Enter
    And A presses the down arrow twice
    Then the menu's second entry has the focus, or its only one
    When A presses Escape
    Then the chat's menu button has the focus

  @shell:desktop @shell:web @needs:mute
  Scenario: Escape closes a menu over the profile first, then the profile
    When A opens the profile of the chat with B
    And A opens the chat's menu with Enter
    And A presses Escape
    Then the profile is open and no menu is
    When A presses Escape
    Then the profile is closed

  @needs:search
  Scenario: A found message opens highlighted
    Given A has the chat with B open
    And B sends "find and jump"
    When A searches the chat with B for "find and jump"
    And A opens the search's first result
    Then "find and jump" shows highlighted

  @needs:search
  Scenario: The search says how far it looked
    Given A has a chat with B
    When A searches the chat list for the word "nowhere to be found"
    Then the search says how far it looked, in the list and in the chat with B

  Scenario: A quote opens the message it answers, however far up it is
    Given B sends "the first word"
    And B sends 70 numbered messages "between"
    And B replies to "the first word" with "about that"
    And A has the chat with B open
    When A clicks the quote of "about that"
    Then "the first word" shows highlighted in the chat with B

  @needs:profile
  Scenario Outline: Show in chat from the <place> closes it and jumps to the message
    Given B sends <what>
    And A opens the profile of the chat with B
    When A chooses Show in chat on <what> in the <place>
    Then the profile is closed
    And <what> shows highlighted in the chat with B

    Examples:
      | place      | what                     |
      | Files tab  | a document               |
      | Voice tab  | a voice message          |
      | Links tab  | "https://example.org/go" |

  Scenario: Show in chat from the viewer closes it and jumps to the photo
    Given B sends a photo
    And A opens B's last photo
    When A chooses Show in chat in the viewer
    Then the viewer is closed
    And B's last photo shows highlighted in the chat with B

  @needs:forward @needs:forwardOrigin @needs:savedMessages
  Scenario: Forwarded from opens the chat it came from at the message
    Given B sends "go to the original"
    And A forwards "go to the original" to A's own notes
    When A opens the Forwarded from of "go to the original" in A's own notes
    Then "go to the original" shows highlighted in the chat with B

  Scenario: The first message of an empty chat does not jump as it comes
    Given A has a chat with B
    And A has the chat with B open
    Then B sends "the very first", and it comes in at its place

  Scenario: A message sent from further up the chat shows at once
    Given the chat with B has at least 2 pages of history
    And A has the chat with B open
    When A scrolls up the chat and sends "from up here"
    Then "from up here" shows in the thread
    And the newest message shows

  @needs:firstMessage
  Scenario: Go to first message shows its progress, then the first message
    Given the chat with B has at least 3 pages of history
    And A has the chat with B open
    When A chooses Go to first message
    Then a popup counts the messages loaded, with a progress bar and Cancel
    And the chat's first message shows highlighted, in view
    And the thread has Go to first message and Scroll to newest messages
    When A scrolls down
    Then the thread pages forward from the first message
    When A chooses Scroll to newest messages
    Then the newest message shows
    When A chooses Go to first message
    Then the first message shows at once, without a popup

  @needs:firstMessage @needs:ghost
  Scenario: A chat read in ghost mode and left at its first message counts only what came since
    Given the chat with B has at least 3 pages of history
    And A turns ghost mode on
    And B sends "seen at the end"
    When A reads the chat with B
    And A pages the chat with B back to its first message
    Then A has the same first message of the chat with B as B
    And the chat with B shows 0 unread
    When B sends "sent meanwhile"
    Then the chat with B shows 1 unread

  @needs:groupMembers
  Scenario: A group's profile lists who is in it, and a member's profile leads to their chat
    Given A and B are in the group "Test group"
    When A opens the profile of the group "Test group"
    Then its members are listed, A as "You" and B
    When A chooses B among the members
    Then the profile of B shows
    When A writes to them from the profile
    Then the chat with B is open

  @needs:profile
  Scenario: A chat's name opens its profile, whose Media tab opens the viewer
    Given B sends a photo
    And A has the chat with B open
    When A opens the profile of the chat with B
    Then the profile's Media tab lists B's last photo
    When A opens B's last photo from the Media tab
    Then the viewer shows the photo larger than half the screen

  Scenario: The buttons that scroll down stand beside the messages
    Given the chat with B has at least 2 pages of history
    And A has the chat with B open
    When A scrolls up the thread
    Then the buttons that scroll stand beside the messages, or at the edge where there is no room

  @needs:forums @needs:mute
  Scenario: A forum's list of topics has its row's menu in the header
    Given A and B are in the forum "Test forum"
    When A opens the forum "Test forum"
    And A mutes the forum in the menu of the topic list
    Then the group "Test forum" is muted

  @needs:forums @needs:search
  Scenario: A forum is searched from its list of topics
    Given A and B are in the forum "Test forum"
    And B sends "the blue kettle" in the topic "Test topic" of the forum "Test forum"
    When A opens the forum "Test forum"
    And A searches the topic list for "no such words"
    Then the topic list still shows, with nothing found
    When A searches the topic list for "blue kettle"
    Then "the blue kettle" shows highlighted
