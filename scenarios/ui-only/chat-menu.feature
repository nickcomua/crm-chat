Feature: Menus, Details and Settings

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open

  Scenario: Call says calls are not supported, and does nothing else
    When A chooses Call
    Then a notice says calls are not supported yet
    And the notice goes by itself within 10 seconds
    And no dialog opens, no message is sent, and the chat stays open

  Scenario: The menu's last line names the build
    When A opens the menu
    Then its last line, Build, reads "crm-chat " and a version
    And the menu has nothing called More or About this build

  Scenario: A message's Details show the time to the second and the ids
    Given B sends "details please"
    When A opens the Details of "details please"
    Then the Details show the time to the second
    And the Details show the message, sender and chat ids
    And a private chat's Details have no Copy link

 
  Scenario: A photo's Details show its size, type and dimensions
    Given B sends a photo
    When A opens the Details of B's last photo
    Then the Details show the photo's size, type and dimensions

  Scenario: Messages can be selected, and the selection cancelled
    Given B sends 2 numbered messages "select"
    When A selects "select 1" and "select 2"
    Then 2 messages are selected
    When A cancels the selection
    Then no message is selected

  @needs:autoDelete
  Scenario: The Auto-delete menu shows and marks the timer
    When A chooses 1 day in the Auto-delete menu
    Then the menu closes
    And the chat menu shows the 1 day timer
    And the Auto-delete menu marks 1 day, and only it
    When A chooses Off in the Auto-delete menu
    Then the chat menu shows Off

  @needs:ghost
  Scenario: Settings switch ghost mode on and off
    When A switches Ghost mode on in Settings
    Then Ghost mode is on
    When A switches Ghost mode off in Settings
    Then Ghost mode is off

  @needs:firstMessage
  Scenario: Settings show the background download's progress, and its end
    When A switches "Download all chats in the background" on in Settings
    Then Settings show "Downloaded N of M chats" or "All M chats downloaded"
    When A switches it off
    Then the line in Settings goes

  @needs:delete @needs:kept
  Scenario: The Deleted messages list goes to a message, and Clear asks first
    Given B sends "deleted, listed"
    And B deletes "deleted, listed"
    When A opens Deleted messages from the chat menu
    Then the list has "deleted, listed"
    When A chooses "deleted, listed" in the list
    Then the list is closed
    And "deleted, listed" shows highlighted
    When A opens Deleted messages from the chat menu
    And A chooses Clear
    Then A is asked to confirm first
