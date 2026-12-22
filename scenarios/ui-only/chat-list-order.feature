Feature: What the chat list shows when chats move in it
  A chat with a new message goes to the top. At its top the list shows it
  there; scrolled down, the chats being looked at stay where they are.

  Background:
    Given A has 40 groups and 40 channels

  Scenario: At the top of the list, the chat that moves up shows
    When B sends "one" in the group "Long 30"
    Then the chat list shows "Long 30", then "Test channel", then "Long 1" at its top
    When B sends "two" in the group "Long 31"
    Then the chat list shows "Long 31", then "Long 30", then "Test channel" at its top

  @needs:pinChats
  Scenario: At the top of the list, the chat that moves up shows below the pinned ones
    When A pins the group "Long 2"
    Then the chat list shows "Long 2", then "Test channel", then "Long 1" at its top
    When B sends "one" in the group "Long 30"
    Then the chat list shows "Long 2", then "Long 30", then "Test channel" at its top
    When A scrolls the chat list down by 10 chats
    And B posts "two" in the channel "Media 37"
    Then the chats on the screen stay where they are, with another one above them

  Scenario: Scrolled down, the chats on the screen stay when another goes above them
    When A scrolls the chat list down by 10 chats
    And B posts "one" in the channel "Media 37"
    Then the chats on the screen stay where they are, with another one above them
    When B sends "two" in the group cut by the list's top edge
    Then it goes, and the chats on the screen stay where they are

  Scenario: A folder does as the whole list
    When A chooses the folder "Work"
    Then the chat list shows "Long 1", then "Long 5", then "Long 9" at its top
    When B sends "one" in the group "Long 37"
    Then the chat list shows "Long 37", then "Long 1", then "Long 5" at its top
    When A scrolls the chat list down by 5 chats
    And B posts "two" in the channel "Media 37"
    Then the chats on the screen stay where they are, with another one above them
    When B sends "three" in the group cut by the list's top edge
    Then it goes, and the chats on the screen stay where they are
