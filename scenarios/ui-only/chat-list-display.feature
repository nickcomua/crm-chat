Feature: How the chat list and header show state

  Background:
    Given A has a chat with B
    And A is online

  @needs:pinChats
  Scenario: A pinned chat's row shows the pin
    When A pins the chat with B
    Then the chat with B's row shows the pin
    When A unpins the chat with B
    Then the chat with B's row shows no pin

  @needs:markUnread
  Scenario: A chat marked unread shows the mark
    When A marks the chat with B unread
    Then the chat with B's row shows the marked-unread mark

  @needs:archive
  Scenario: The Archive is in the menu, not a row of the list
    When A archives the chat with B
    Then the chat list has no Archive row
    When A opens Archived chats from the menu
    Then the Archive lists the chat with B
    When A goes back to the chats
    Then the chat list shows

  Scenario: Unread shows as a badge with the count, and no badge at 0
    Given A reads the chat with B
    When B sends 3 numbered messages "badge"
    Then the chat with B's row shows the badge "3"
    When A reads the chat with B
    Then the chat with B's row shows no badge

  @needs:typing
  Scenario: B typing shows in the header and the row
    Given A has the chat with B open
    When B starts typing
    Then the header says "typing…"
    And the chat with B's row says "typing…"

  @needs:recordingStatus
  Scenario: B recording shows in the header
    Given A has the chat with B open
    When B starts recording a voice message
    Then the header says "recording a voice message…"

  @needs:savedMessages @needs:savedTopics
  Scenario: Saved Messages' "Show all saved messages" goes back to the chats
    Given B sends "saved for later"
    And A forwards "saved for later" to A's own notes
    And A opens A's own notes
    When A opens the profile of A's own notes and chooses the chat with B
    Then the messages saved from the chat with B show
    When A chooses Show all saved messages
    Then the profile's Chats tab is selected, without a Messages tab

  @needs:profile
  Scenario: A profile's Files and Voice tabs list B's files, and a voice message plays from there
    Given B sends a document
    And B sends a voice message
    When A opens the profile of the chat with B
    Then the Files tab lists B's last document
    And the Voice tab lists B's last voice message
    When A plays B's last voice message from the Voice tab
    Then it plays, and the chat stays open behind the profile

  # What a stranger wrote is all there is to choose by: the chat opens once it
  # is accepted.
  @needs:requests @needs:thirdAccount
  Scenario: A message request shows the whole message
    Given B is a stranger to A
    When B sends "Hello, we met at the market on Saturday: you asked for the name of the shop with the blue door, and I have found it"
    Then the message request reads "Hello, we met at the market on Saturday: you asked for the name of the shop with the blue door, and I have found it" in full
    And deleting B's message request asks first, and Cancel leaves it

  Scenario: The row of an empty chat says so
    Then under B's name in the chat list is "No messages yet"
    When B sends "the first of all"
    Then under B's name in the chat list is "the first of all"
