Feature: Channels, topics and comments
  A joins a public channel by its link and leaves it again; a forum's
  topics are their own threads; a channel post takes comments.

  Background:
    Given A has a chat with B
    And A is online

  @needs:join @needs:publicChannels
  Scenario: Joining a public channel by its link, and leaving it
    Given A is not in the channel "Test channel"
    When A opens the link to the channel "Test channel"
    Then A sees the channel "Test channel" with its posts, not joined
    When A joins the channel "Test channel"
    Then the channel "Test channel" is in the chat list
    And A cannot write in the channel "Test channel"
    When A leaves the channel "Test channel"
    Then the channel "Test channel" is not in the chat list

  @needs:join @needs:publicChannels
  Scenario: A link to a post opens the channel at that post
    When A opens the link to the newest post of the channel "Test channel"
    Then A sees the newest post of the channel "Test channel"

  @needs:join @needs:publicChannels
  Scenario: An invite link says what it leads to
    When A opens the invite link to the channel "Test channel"
    Then A is shown the title "Test channel" and its member count

  @needs:join
  Scenario: A broken invite link says so
    When A opens a broken invite link
    Then A is told the invite link is broken or has expired

  @needs:forums
  Scenario: A forum's topics are their own threads
    Given A and B are in the forum "Test forum"
    When B sends "in the topic" in the topic "Test topic" of the forum "Test forum"
    Then the topic "Test topic" of the forum "Test forum" shows 1 unread
    And the preview of the topic "Test topic" of the forum "Test forum" reads "in the topic"
    When A sends "A in the topic" to the topic "Test topic" of the forum "Test forum"
    Then B receives "A in the topic" in the topic "Test topic" of the forum "Test forum"

  @needs:comments
  Scenario: Commenting on a channel post
    Given A is in the channel "Test channel"
    And B posts "comment on me" in the channel "Test channel"
    When A comments "a comment" on "comment on me"
    Then B receives "a comment" as a comment on "comment on me"
    And "comment on me" counts 1 comment

  @needs:join @needs:publicChannels
  Scenario: A video in a channel post arrives and downloads whole
    Given A is in the channel "Test channel"
    When B posts a video in the channel "Test channel"
    Then A receives a video from B in the channel "Test channel" within 30 seconds
    And B's last video in the channel "Test channel" downloads whole, with the bytes B sent

  @needs:join @needs:publicChannels
  Scenario: A photo in a channel post arrives and downloads whole
    Given A is in the channel "Test channel"
    When B posts a photo in the channel "Test channel"
    Then A receives a photo from B in the channel "Test channel" within 30 seconds
    And B's last photo in the channel "Test channel" downloads whole, with the bytes B sent
