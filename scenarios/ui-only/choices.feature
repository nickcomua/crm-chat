Feature: One entry for one thing, and choices that stay

  What a chat tells of and whom it tells is behind one entry each, "Mute"
  and "Ghost mode", in every menu that has them. What only turns off and on
  does that at once.

  Background:
    Given A has a chat with B
    And A is online

  @needs:mute
  Scenario: Both menus of a chat have one entry to mute it
    Then the row's menu and the chat's menu have one entry for notifications, with what the network can behind it

  @needs:mute @needs:muteFor
  Scenario: A mutes a chat until a time, from the chat's menu
    When A mutes the chat with B until "In 1 hour" in the chat's menu
    Then the chat with B is muted
    When 2 hours pass on the network
    And B sends "heard again"
    Then the chat with B is not muted

  # WhatsApp mutes a channel for good or not at all; Telegram also for a time.
  @needs:mute @needs:muteFor @needs:join
  Scenario: A channel is muted only as its network takes it
    Given A is in the channel "Test channel"
    Then Mute in the row's menu of the channel "Test channel" offers a time only where the network takes one
    When A mutes the channel "Test channel" with the first choice there is
    Then the channel "Test channel" is muted

  @needs:mute @needs:muteFor
  Scenario: Back shuts what Mute opened, then the menu
    When A opens Mute in the chat's menu
    And A presses Escape
    Then the chat's menu is open, and Mute in it is shut

  @needs:ghost
  Scenario: Ghost mode is one entry, in the menu and in the profile
    Then the chat menu has one entry for ghost mode, set to "As in Settings", with "As in Settings", "On with B", "Off with B" and "Only in this chat"
    When A chooses "Only in this chat" for ghost mode in the chat's menu
    Then the chat menu says ghost mode is "Only in this chat"
    When A chooses "Off with B" for ghost mode in the chat's menu
    And A restarts the app
    Then the chat menu says ghost mode is "Off with B"
    When A opens the profile of the chat with B
    Then the profile marks ghost mode "Off with B"

  @needs:ghost @needs:groups
  Scenario: A group's ghost mode is as in Settings, or on there alone
    Given A and B are in the group "Test group"
    When A has the group "Test group" open
    Then the chat menu has one entry for ghost mode, set to "As in Settings", with "As in Settings" and "Only in this chat"

  @needs:deleteForAll
  Scenario: The box for B's copy is as A left it, for messages and never for the chat
    Given A sends "one to delete" to the chat with B
    And A sends "two to delete" to the chat with B
    And A sends "three to delete" to the chat with B
    Then the Delete dialog of "one to delete" has the box for B's copy ticked, where A may choose
    When A deletes "one to delete" and leaves B's copy, where A may choose
    Then the Delete dialog of "two to delete" has the box for B's copy not ticked, where A may choose
    When A restarts the app
    Then the Delete dialog of "two to delete" has the box for B's copy not ticked, where A may choose
    When A deletes "two to delete" for everyone
    Then the Delete dialog of "three to delete" has the box for B's copy ticked, where A may choose
    And the question about deleting the chat with B has no box ticked
