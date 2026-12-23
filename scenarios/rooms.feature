Feature: Looking after groups, channels and folders
  Who is in a group and what they are there, its name, its links and those
  who ask to come in, its history and its topics; a channel of one's own;
  folders; and what one notes of a person. All of it happens in groups and
  channels made for these scenarios.

  Background:
    Given A has a chat with B
    And A is online

  @needs:groupAdmin @needs:members
  Scenario: A group says who is in it
    Given A has the group "Own group" of its own with B in it
    Then the group "Own group" has 2 members
    And B is a member of the group "Own group"

  @needs:groupAdmin @needs:members @needs:moderation
  Scenario: B becomes an admin, a member again, and is removed
    Given A has the group "Own group" of its own with B in it
    When A makes B an admin of the group "Own group"
    Then B is an admin of the group "Own group"
    When A makes B a plain member of the group "Own group"
    Then B is a member of the group "Own group"
    When A removes B from the group "Own group"
    Then B is not in the group "Own group"

  @needs:groupAdmin @needs:members @needs:moderation @needs:memberTags @needs:adminLog
  Scenario: An admin has words beside the name, and what admins do is told
    Given A has the group "Own group" of its own with B in it
    When A makes B an admin of the group "Own group" called "cook"
    Then B is an admin of the group "Own group" called "cook"
    And the recent actions in the group "Own group" name B
    When A makes B a plain member of the group "Own group"
    Then B is a member of the group "Own group"

  @needs:groupAdmin @needs:editChat
  Scenario: A group gets another name
    Given A has the group "Own group" of its own with B in it
    When A puts "Renamed" before the name of the group "Own group"
    Then B sees "Renamed" before the name of the group "Own group"
    When A takes "Renamed" off the name of the group "Own group"
    Then B sees the group "Own group" by its old name

  @needs:groupAdmin @needs:members @needs:moderation @needs:inviteLinks @needs:invites
  Scenario: An admin lets in who came by an invite link
    Given A has the group "Own group" of its own with B in it
    When A removes B from the group "Own group"
    And A makes an invite link to the group "Own group" that asks
    And B asks to join the group "Own group" by that link
    Then B is among those who ask to join the group "Own group"
    When A lets B into the group "Own group"
    Then B is a member of the group "Own group"
    When A ends that invite link of the group "Own group"
    Then that invite link of the group "Own group" has ended

  @needs:groupAdmin @needs:members @needs:moderation @needs:inviteMembers
  Scenario: Who lets nobody add them is sent an invite
    Given A has the group "Own group" of its own with B in it
    When A removes B from the group "Own group"
    And B lets nobody add them to the group "Own group"
    Then A cannot add B to the group "Own group"
    When A sends B an invite to the group "Own group"
    And B takes the invite to the group "Own group"
    Then B is a member of the group "Own group"

  @needs:groupAdmin @needs:inviteLinks @needs:invites
  Scenario: A link into a group says where it leads
    Given A has the group "Own group" of its own with B in it
    When A opens the invite link to the group "Own group"
    Then A is shown the title "Own group" and its member count

  @needs:groupAdmin @needs:clearHistory @needs:clearForAll
  Scenario: A group's history is cleared for everyone
    Given A has the group "Own group" of its own with B in it
    When A sends "soon cleared" to the group "Own group"
    Then B receives "soon cleared" in the group "Own group"
    When A clears the history of the group "Own group" for everyone
    Then neither A nor B has "soon cleared" in the group "Own group"

  @needs:groupAdmin @needs:clearHistory
  Scenario: A group is emptied for A alone and stays in the list
    Given A makes a group "Emptied by A" with B
    When A sends "gone for A" to the group "Emptied by A"
    Then B receives "gone for A" in the group "Emptied by A"
    When A clears the history of the group "Emptied by A"
    Then "gone for A" is gone from the group "Emptied by A"
    And the group "Emptied by A" is in the chat list

  @needs:forums @needs:manageTopics
  Scenario: A forum's topic is made, renamed, pinned and closed
    Given A has the forum "Own forum" of its own
    When A makes the topic "Plans" in the forum "Own forum"
    And A renames the topic "Plans" in the forum "Own forum" to "Old plans"
    Then the forum "Own forum" has the topic "Old plans"
    When A pins the topic "Old plans" in the forum "Own forum"
    Then the topic "Old plans" in the forum "Own forum" is pinned
    When A closes the topic "Old plans" in the forum "Own forum"
    Then the topic "Old plans" in the forum "Own forum" is closed

  @needs:editFolders
  Scenario: A folder is made and deleted
    When A makes the folder "Own folder" with the chat with B in it
    Then the chat with B is in the folder "Own folder"
    When A deletes the folder "Own folder"
    Then A has no folder "Own folder"

  @needs:groupAdmin @needs:related
  Scenario: A person's profile names the groups A shares with them
    Given A has the group "Own group" of its own with B in it
    Then the group "Own group" is among the groups A shares with B

  @needs:related
  Scenario: A keeps a note about B
    When A notes "met at the fair" about B
    Then the profile of B has the note "met at the fair"
    When A deletes the note about B
    Then the profile of B has no note

  @needs:newChannel
  Scenario: A post in a channel of one's own says how many saw it
    Given A has the channel "Own channel" of its own
    When A sends "first post" to the channel "Own channel"
    Then the post "first post" in the channel "Own channel" says how many saw it

  @needs:groupAdmin @needs:pinChats @needs:orderPins
  Scenario: Pinned chats are put in another order
    Given A has the group "Own group" of its own with B in it
    When A pins the group "Own group"
    And A pins the chat with B
    And A moves the group "Own group" above the chat with B
    Then the group "Own group" is above the chat with B
    When A unpins the group "Own group"
    And A unpins the chat with B
