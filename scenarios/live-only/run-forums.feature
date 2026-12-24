Feature: What a forum's admins and members do, on the network itself
  All of it in the one forum the run makes through the app
  (integration/networks/src/servers.rs), with B in it by its invite.

  Background:
    Given A has a chat with B
    And A is online

  @needs:runForums @needs:startThreads
  Scenario: B answers a post of A's
    Given A and B are in the forum "Test forum"
    When A makes the topic "ideas" for posts in the forum "Test forum"
    Then B has the forum "Test forum" with the topic "ideas"
    When A starts the thread "First idea" in the topic "ideas" of the forum "Test forum" with "what about tea"
    And B answers "rather coffee" in the post "First idea" of the topic "ideas" of the forum "Test forum"
    Then A reads "rather coffee" in the post "First idea" of the topic "ideas" of the forum "Test forum"

  @needs:runForums
  Scenario: A topic opens at its first unread message
    Given A and B are in the forum "Test forum"
    When B sends "unread one" in the topic "Test topic" of the forum "Test forum"
    And B sends "unread two" in the topic "Test topic" of the forum "Test forum"
    Then the topic "Test topic" of the forum "Test forum" shows 2 unread
    And the topic "Test topic" of the forum "Test forum" opens at "unread one"

  @needs:runForums @needs:moderation @needs:topicRules @needs:writeRules
  Scenario: A topic takes no messages from the members, then all of them again
    Given A and B are in the forum "Test forum"
    When A lets nobody write in the topic "Test topic" of the forum "Test forum"
    Then B may not write in the topic "Test topic" of the forum "Test forum"
    When A lets everyone write in the topic "Test topic" of the forum "Test forum"
    Then B may write in the topic "Test topic" of the forum "Test forum"

  @needs:runForums @needs:moderation @needs:slowMode @needs:writeRules
  Scenario: Slow mode binds B in one topic
    Given A and B are in the forum "Test forum"
    When A lets one message in 30 seconds into the topic "Test topic" of the forum "Test forum"
    And A lets one message in 0 seconds into the topic "Test topic" of the forum "Test forum"
    Then B may write in the topic "Test topic" of the forum "Test forum"

  @needs:runForums @needs:noticeLevels
  Scenario: A forum and one of its topics tell of different things
    Given A and B are in the forum "Test forum"
    When A wants to hear of the group "Test forum" only when mentioned
    And A wants to hear of everything in the topic "Test topic" of the forum "Test forum"
    Then the group "Test forum" tells A only of mentions
    And the topic "Test topic" of the forum "Test forum" tells A of everything
    When A wants to hear of everything in the group "Test forum"
    Then the group "Test forum" tells A of everything

  @needs:runForums @needs:pinMessages
  Scenario: A message of a topic is pinned
    Given A and B are in the forum "Test forum"
    When A sends "pinned here" to the topic "Test topic" of the forum "Test forum"
    Then B receives "pinned here" in the topic "Test topic" of the forum "Test forum"
    When A pins "pinned here" in the topic "Test topic" of the forum "Test forum"
    Then B sees "pinned here" in the topic "Test topic" of the forum "Test forum" pinned
    When A unpins "pinned here" in the topic "Test topic" of the forum "Test forum"

  @needs:runForums @needs:members @needs:adminLog
  Scenario: A deletes what B wrote, and the log says so
    Given A and B are in the forum "Test forum"
    Then B is a member of the group "Test forum"
    When B sends "out of place" in the topic "Test topic" of the forum "Test forum"
    Then A has "out of place" exactly once in the topic "Test topic" of the forum "Test forum"
    When A deletes "out of place" in the topic "Test topic" of the forum "Test forum" for everyone
    Then "out of place" is gone from the topic "Test topic" of the forum "Test forum"
    And the recent actions in the group "Test forum" name B

  @needs:runForums @needs:search
  Scenario: A finds what was written in a forum
    Given A and B are in the forum "Test forum"
    When A sends "a rare kingfisher" to the topic "Test topic" of the forum "Test forum"
    Then B receives "a rare kingfisher" in the topic "Test topic" of the forum "Test forum"
    When A searches the group "Test forum" for "kingfisher"
    Then the newest message the search finds is "a rare kingfisher"

  @needs:runForums @needs:groupEvents @needs:makeEvents
  Scenario: A plans something with a forum
    Given A and B are in the forum "Test forum"
    When A plans the event "Test supper" at "The old mill" in the group "Test forum"
    Then the group "Test forum" plans "Test supper" at "The old mill"
    And B finds "Test supper" among the plans of the group "Test forum"
    When A comes to "Test supper" in the group "Test forum"
    Then A is among those who come to "Test supper" in the group "Test forum"
