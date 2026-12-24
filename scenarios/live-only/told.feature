Feature: Cards, grey lines and stickers between two of our own apps
  What both sides see of one act. Every group is made for the run and goes at
  its end. The page's side is checked on the mock.

  Background:
    Given A has a chat with B
    And A is online

  # Signal's client adds the card itself, unless link previews are off on the
  # person's phone: there is nothing to choose (`linkCard`).
  @only:signal
  Scenario: A link arrives with its card
    When A sends "see https://signal.org/blog/" to the chat with B
    Then B receives "see https://signal.org/blog/" with a link card

  @only:signal @needs:serviceLines @needs:groupAdmin @needs:autoDelete
  Scenario: What an admin does in a group is told to both
    Given A has the group "Told group" of its own that B was never in
    Then the group "Told group" tells A that A "created the group"
    When A adds B to the group "Told group"
    Then the group "Told group" tells A and B that A "added …"
    When A puts "New" before the name of the group "Told group"
    Then the group "Told group" tells A and B that A "changed the name to “New …”"
    When A makes B an admin of the group "Told group"
    Then the group "Told group" tells A and B that A "made … an admin"
    When A sets auto-delete in the group "Told group" to 1 day
    Then the group "Told group" tells A and B that A "set messages to disappear after 1 day"

  @only:signal @needs:serviceLines @needs:groupAdmin @needs:moderation @needs:groupModeration @needs:groupRules
  Scenario: That only admins write is told to a plain member
    Given A is a plain member of B's group "Quiet group"
    And 10 seconds pass
    When B lets only admins write in the group "Quiet group"
    Then the group "Quiet group" tells that B "let only admins write" within 30 seconds

  @only:signal @needs:groupAdmin @needs:deleteForAll
  Scenario: An admin deletes what another wrote in the group
    Given A has the group "Own group" of its own with B in it
    When B sends "taken down by A" in the group "Own group"
    And A deletes "taken down by A" for everyone
    Then neither A nor B has "taken down by A" in the group "Own group"

  @only:signal @needs:stickers @needs:stickerPacks
  Scenario: A sticker of a pack A has not added
    When A sends a sticker from the pack "Test pack" to the chat with B
    Then B receives a sticker from the pack "Test pack"

  # The phone writes a new group into the account's shared list; only then
  # can the mute go there. The log tells how many wait.
  @only:signal @needs:groupAdmin @needs:mute
  Scenario: A new group's mute is still there after a long time
    Given A has the group "Muted long" of its own with B in it
    When A mutes the group "Muted long"
    And 1260 seconds pass
    And A restarts the app
    And A is online
    Then the group "Muted long" is muted
