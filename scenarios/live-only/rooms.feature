Feature: Looking after groups, channels and folders, on the network itself
  What the mock can only pretend: here the network has to do it. Every group,
  channel and folder is made for the run and goes at its end. The page's side
  of the same is checked on the mock.

  Background:
    Given A has a chat with B
    And A is online

  @only:telegram @needs:newChannel
  Scenario: A signed post says who wrote it
    Given A has the channel "Own channel" of its own
    When A has the posts in the channel "Own channel" signed
    And A sends "signed post" to the channel "Own channel"
    Then the post "signed post" in the channel "Own channel" says that A wrote it

  @needs:groupAdmin @needs:editFolders
  Scenario: Folders are put in another order
    Given A has the group "Own group" of its own with B in it
    When A makes the folder "Folder one" with the group "Own group" in it
    And A makes the folder "Folder two" with the group "Own group" in it
    Then the folder "Folder one" is before the folder "Folder two"
    When A puts the folder "Folder two" before the folder "Folder one"
    Then the folder "Folder two" is before the folder "Folder one"
    When A deletes the folder "Folder two"
    And A deletes the folder "Folder one"
    Then A's folders are as they were

  @only:telegram @needs:newChannel @needs:editFolders @needs:shareFolders
  Scenario: A folder's link shows what is in it, until it is ended
    Given A has the channel "Own channel" of its own
    When A makes the folder "Shared one" with the channel "Own channel" in it
    And A makes a link to the folder "Shared one"
    Then B sees the folder "Shared one" with 1 chat behind that link
    And B is not in the channel "Own channel"
    When A ends the link to the folder "Shared one"
    Then that link leads B to no folder
    When A deletes the folder "Shared one"
    Then A's folders are as they were

  @only:telegram @needs:join @needs:profile @needs:related
  Scenario: A public channel has its badge, and channels like it are named
    When A looks at the public channel "https://t.me/telegram"
    Then that channel has the badge "Verified"
    And channels like that channel are named

  @needs:groupAdmin @needs:members @needs:profile @needs:presence
  Scenario: A group says how many are online in it
    Given A has the group "Own group" of its own with B in it
    When B comes online
    Then the group "Own group" says how many are online, B among them

  @needs:groupAdmin @needs:editChat @needs:profile
  Scenario: B reads the description A gives a group
    Given A has the group "Own group" of its own with B in it
    And the description of the group "Own group" is "Made for a test"
    Then the profile of the group "Own group" says "Made for a test" within 90 seconds
    And B reads "Made for a test" in the profile of the group "Own group"
    And the old description of the group "Own group" is put back

  @needs:groupAdmin @needs:members @needs:moderation @needs:groupModeration @needs:limitMembers @needs:writeRules
  Scenario: B may only read for a while
    Given A has the group "Strict group" of its own with B in it
    When A lets B write nothing in the group "Strict group"
    Then the group "Strict group" lists B as restricted
    And B cannot write in the group "Strict group"
    When A makes B a plain member of the group "Strict group"
    Then B is a member of the group "Strict group"
    And B can write in the group "Strict group"

  @needs:groupAdmin @needs:members @needs:moderation @needs:groupModeration @needs:limitMembers @needs:join
  Scenario: B is banned, and let in again
    Given A has the group "Strict group" of its own with B in it
    When A bans B from the group "Strict group"
    Then the group "Strict group" lists B as banned
    And B is not in the group "Strict group"
    And B cannot come back into the group "Strict group" by its link
    When A lifts B's ban from the group "Strict group"
    And A adds B to the group "Strict group"
    Then B is a member of the group "Strict group"

  @needs:groupAdmin @needs:clearHistory @needs:clearForAll
  Scenario: A part of a group's history is cleared for A alone
    Given A makes a group "Some days" with B
    When A sends "cleared by date" to the group "Some days"
    And 35 seconds pass
    And A sends "kept by date" to the group "Some days"
    Then B receives "kept by date" in the group "Some days"
    When A clears the time of "cleared by date" from the group "Some days"
    Then the group "Some days" has "kept by date" and not "cleared by date" for A
    And B has both "cleared by date" and "kept by date" in the group "Some days"

  @needs:groupAdmin @needs:mute @needs:markUnread
  Scenario: Several groups are muted and marked read
    Given A has the group "Own group" of its own with B in it
    And A has the group "Second group" of its own with B in it
    When B sends "unread one" in the group "Own group"
    And B sends "unread two" in the group "Second group"
    Then the groups "Own group" and "Second group" have something unread
    When A marks the groups "Own group" and "Second group" read
    Then the groups "Own group" and "Second group" have nothing unread
    When A mutes the groups "Own group" and "Second group"
    Then the group "Own group" is muted
    And the group "Second group" is muted
    When A unmutes the group "Own group"
    And A unmutes the group "Second group"

  @needs:forums @needs:manageTopics
  Scenario: A topic is muted by itself and gets an icon
    Given A has the forum "Own forum" of its own
    When A makes the topic "Quiet" in the forum "Own forum"
    And A mutes the topic "Quiet" in the forum "Own forum"
    Then the topic "Quiet" in the forum "Own forum" is muted, and the forum is not
    When A gives the topic "Quiet" in the forum "Own forum" an icon
    Then the topic "Quiet" in the forum "Own forum" has that icon

  @only:whatsapp @needs:join
  Scenario: Any emoji goes under a post of a public channel
    When A opens the link to the channel "Test channel"
    And A joins the channel "Test channel"
    And A gives the newest post of the channel "Test channel" the reaction "🦔"
    Then the newest post of the channel "Test channel" has the reaction "🦔" for A and B
    When A leaves the channel "Test channel"
    Then the channel "Test channel" is not in the chat list

  @only:whatsapp @needs:groupAdmin @needs:members @needs:groupModeration @needs:inviteMembers
  Scenario: Who lets nobody add them, and was never in the group, is sent an invite
    Given A has the group "New to B" of its own that B was never in
    When B lets nobody add them to the group "New to B"
    Then A cannot add B to the group "New to B"
    When A sends B an invite to the group "New to B"
    And B takes the invite to the group "New to B"
    Then B is a member of the group "New to B"

  # At a restart the test build reads the account's shared list anew, so the
  # last look shows what Signal has.
  @only:signal @needs:groupAdmin @needs:mute
  Scenario: A group made just now is muted for the whole account
    Given A has the group "Just made" of its own with B in it
    When A mutes the group "Just made"
    Then the group "Just made" is muted
    When 60 seconds pass
    And A restarts the app
    And 10 seconds pass
    Then the group "Just made" is muted
    When A unmutes the group "Just made"
    Then the group "Just made" is not muted
