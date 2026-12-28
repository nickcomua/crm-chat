Feature: Menus, Details and Settings

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open

  # No network's client here calls: a button that only says so is not shown.
  Scenario: Nothing offers a call
    Then the chat's header and menu offer no call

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

  # What a message allows is its network's word, not the page's guess.
  Scenario: B's message offers its reactions and no editing
    Given B sends "yours to keep"
    When A opens the menu of "yours to keep"
    Then the message menu offers reactions
    And the message menu has "Reply" and no "Edit"

  @needs:delete
  Scenario: What the Delete dialog offers for B's message is done
    Given B sends "theirs to delete"
    When A deletes "theirs to delete" as its Delete dialog offers
    Then "theirs to delete" is gone, or A was told that only its own messages can be deleted

  @needs:delete
  Scenario: The Delete dialog says whether B loses the message too
    Given A sends "whose copy goes" to the chat with B
    When A deletes "whose copy goes" as its Delete dialog offers
    Then "whose copy goes" is gone, or A was told that only its own messages can be deleted
    And B has "whose copy goes" still only if the dialog said that it goes for A alone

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

  # Networks' shortest timers are a day long, so only the mock, whose clock
  # moves, can wait for one. The rule is every network's: a timer takes
  # nothing from this client.
  @needs:autoDelete @needs:kept
  Scenario: Messages whose timer ran out stay, marked expired
    Given A sets auto-delete in the chat with B to 1 day
    When B sends a photo
    And B sends "gone in a day"
    And A sends "mine, for a day" to the chat with B
    Then "mine, for a day" is marked sent
    And A receives a photo from B in the chat with B
    When 25 hours pass on the network
    Then "gone in a day" stays, marked expired
    And "mine, for a day" stays, marked expired
    And the photo stays with its picture, marked expired

  @needs:ghost
  Scenario: Settings switch ghost mode on and off
    When A switches Ghost mode on in Settings
    Then Ghost mode is on
    When A switches Ghost mode off in Settings
    Then Ghost mode is off

  @needs:ghost
  Scenario: A person's ghost mode is one switch, in the menu and the profile
    Given A always uses ghost mode with B
    When A opens the profile of the chat with B
    Then the profile marks ghost mode "On with B"
    And the profile says that this goes before Settings, and who still sees A online
    When A chooses "As in Settings" for ghost mode in the profile
    Then the chat menu says ghost mode is "As in Settings"

  # The desktop app's web view laid an unseen scrollbar over the right edge of
  # what scrolls, and it took the clicks on the switches and buttons there.
  # These pages have controls that near the edge; the Shortcuts page has none.
  @shell:desktop @shell:web
  Scenario: What stands at the right edge of Settings takes a click
    Then every control at the right edge of Settings' Data page takes a click
    And every control at the right edge of Settings' Appearance page takes a click
    And every control at the right edge of Settings' Notifications page takes a click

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
