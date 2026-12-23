Feature: What may be written where
  A chat takes messages from this account only as the account's rights in it
  say: an admin with that right posts in a channel, a group may take nothing
  or not this kind of message from its members, and slow mode makes them
  wait. The app says so in the composer's place.

  Background:
    Given A has a chat with B
    And A is online

  @needs:join @needs:moderation @needs:channelAdmins
  Scenario: An admin who may post writes in a channel
    Given A is in the channel "Test channel"
    When B makes A a plain member of the channel "Test channel"
    Then A cannot write in the channel "Test channel"
    When B makes A an admin of the channel "Test channel" who may post
    And A sends "from an admin" to the channel "Test channel"
    Then B receives "from an admin" in the channel "Test channel"
    When B makes A a plain member of the channel "Test channel"
    Then A cannot write in the channel "Test channel"

  @needs:groupAdmin @needs:moderation @needs:groupModeration @needs:groupRules
  Scenario: A group whose members may not write says so
    Given A is a plain member of B's group "Quiet group"
    When B lets only admins write in the group "Quiet group"
    Then A cannot write in the group "Quiet group"
    When B lets everyone write in the group "Quiet group"
    And A sends "allowed again" to the group "Quiet group"
    Then B receives "allowed again" in the group "Quiet group"

  @needs:groupAdmin @needs:moderation @needs:groupModeration @needs:kindRights
  Scenario: A group that takes no photos still takes text
    Given A is a plain member of B's group "Quiet group"
    When B lets nobody send photos in the group "Quiet group"
    Then A cannot send a photo to the group "Quiet group"
    When A sends "only words" to the group "Quiet group"
    Then B receives "only words" in the group "Quiet group"
    When B lets everyone write in the group "Quiet group"

  @needs:groupAdmin @needs:moderation @needs:groupModeration @needs:slowMode
  Scenario: Slow mode makes the next message wait
    Given A is a plain member of B's group "Quiet group"
    When B sets slow mode of 10 seconds in the group "Quiet group"
    And A sends "slow one" to the group "Quiet group"
    Then A has to wait before the next message in the group "Quiet group"
    And A may write again in the group "Quiet group" within 30 seconds
    When A sends "slow two" to the group "Quiet group"
    Then B receives "slow two" in the group "Quiet group"
    When B sets slow mode of 0 seconds in the group "Quiet group"
