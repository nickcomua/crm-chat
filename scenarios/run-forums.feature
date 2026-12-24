Feature: Forums made and run from the app
  Discord's servers: made here, with topics for messages and for posts, an
  invite that lets others in, and taken down again. On the network itself all
  of it happens in one forum, which the run makes once and deletes at its end
  (integration/networks/src/servers.rs).

  Background:
    Given A has a chat with B
    And A is online

  @needs:runForums
  Scenario: A forum made in the app gets topics, and loses one
    Given A has the forum "Den" made in the app
    When A makes the topic "chatter" for messages in the forum "Den"
    And A makes the topic "ideas" for posts in the forum "Den"
    Then the forum "Den" has the topic "chatter"
    And the forum "Den" has the topic "ideas"
    When A renames the topic "chatter" in the forum "Den" to "evenings"
    Then the forum "Den" has the topic "evenings"
    When A deletes the topic "evenings" in the forum "Den"
    Then the forum "Den" has no topic "evenings"

  @needs:runForums
  Scenario: A forum's topics are put into groups
    Given A has the forum "Den" made in the app
    When A makes the group of topics "Rooms" in the forum "Den"
    Then the forum "Den" has the group of topics "Rooms"
    When A deletes the group of topics "Rooms" of the forum "Den"
    Then the forum "Den" has no group of topics "Rooms"

  @needs:runForums @needs:inviteLinks @needs:invites
  Scenario: B comes into A's forum by an invite, and both talk there
    Given A has the forum "Den" made in the app
    When A makes an invite link to the forum "Den"
    And B comes into the forum "Den" by that link
    Then B is in the forum "Den"
    When A makes the topic "lounge" for messages in the forum "Den"
    And A sends "welcome" to the topic "lounge" of the forum "Den"
    Then B receives "welcome" in the topic "lounge" of the forum "Den"
    When A ends that invite link of the forum "Den"
    Then that invite link of the forum "Den" has ended
