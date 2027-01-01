Feature: Badges, head counts and many chats at once
  What the list and a chat's header say of a person or a group, and what is
  done to several chats in one go.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: A verified person has a badge after the name
    When the network says that B is "Verified"
    Then the badge "Verified" stands after the name of the chat with B

  @needs:profile
  Scenario: A business says where it is and what it sells
    When B is a business at "1 Mill Lane", open "Monday: 09:00–17:30"
    Then the profile of B says "1 Mill Lane"
    And the profile of B says "Monday: 09:00–17:30"
    And the profile of B leads to its catalogue

  Scenario: A group says how many of its members are online
    When 14 more people are online in the group "Test group"
    Then the group "Test group" says "online"

  @needs:mute
  Scenario: Several chats are muted at once
    When A chooses the chat with B and the group "Test group"
    And A presses "Mute" for the chosen chats
    Then no chats are being chosen
    And the chat with B is muted
    And the group "Test group" is muted

  @needs:markUnread
  Scenario: All chats are marked read
    When B sends "unread one"
    And B sends "unread two" in the group "Test group"
    And A marks all chats read
    Then no chat is unread

  @needs:topicRules @needs:members @needs:slowMode
  Scenario: What may be written in one topic is set from the topic list
    Given A has the forum "Own forum" of its own
    When A sets slow mode of "30 seconds" in the topic "General" of the forum "Own forum"
    Then the forum "Own forum" has slow mode of 30 seconds
