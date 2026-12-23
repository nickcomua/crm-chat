Feature: What waits for A in a chat
  Messages that mention A, and reactions to A's messages, can be gone
  through one by one until they are all seen.

  Background:
    Given A is online

  @needs:mentions @needs:unseenMentions
  Scenario: The mentions of A are gone through
    Given A and B are in the group "Test group"
    When B mentions A in the group "Test group" with "first for A"
    And B sends 15 numbered messages "between" in the group "Test group"
    And B mentions A in the group "Test group" with "second for A"
    And A goes through the unseen mentions of the group "Test group", "second for A" the last
    Then the group "Test group" has no unseen mention

  @needs:unseenReactions
  Scenario: A reaction to an old message of A's is found
    Given A has a chat with B
    And A sends "to be liked" to the chat with B
    And B sends 15 numbered messages "after it"
    And A reads the chat with B
    When B reacts "👍" to "to be liked"
    And A goes through the unseen reactions of the chat with B, "to be liked" the last
    Then the chat with B has no unseen reaction

  @needs:whoReacted
  Scenario: Who reacted to a message
    Given A has a chat with B
    And A sends "who likes it" to the chat with B
    When B reacts "👍" to "who likes it"
    Then B is among those who reacted to "who likes it", with "👍"

  @needs:quickReaction
  Scenario: A double tap gives the reaction A chose for it
    Given A has a chat with B
    And A's double tap reaction is "👍"
    When B sends "tap me twice"
    And A double taps "tap me twice"
    Then B sees the reaction "👍" from A on "tap me twice"

  @needs:mentions @needs:suggestMentions
  Scenario: Naming someone while typing
    Given A and B are in the group "Test group"
    When A starts naming B in the group "Test group"
    Then A is offered B's name in the group "Test group"

  @needs:formatting
  Scenario: A chosen part of a message is made bold
    Given A has a chat with B
    When A writes "make this strong" to the chat with B, with "strong" made bold
    Then B sees "strong" as bold in "make this strong"

  @needs:quoteReplies
  Scenario: A part of a message is answered
    Given A has a chat with B
    When B sends "tea or coffee tonight"
    And A answers only "coffee" of "tea or coffee tonight" with "that one, please"
    Then "that one, please" quotes only "coffee"

  @needs:replyElsewhere
  Scenario: A message is answered in another chat
    Given A has a chat with B
    And A and B are in the group "Test group"
    When B sends "asked in private"
    And A answers "asked in private" in the group "Test group" with "said to all"
    Then "said to all" in the group "Test group" quotes "asked in private"

  @needs:gifs @needs:saveGifs
  Scenario: A GIF of a chat is saved and sent again
    Given A has a chat with B
    When B sends a GIF
    And A saves the GIF from B
    And A sends the newest saved GIF to the chat with B
    Then B receives a GIF

  @needs:gifs
  Scenario: A GIF is searched for and sent
    Given A has a chat with B
    When A searches GIFs for "cat" and sends the first to the chat with B
    Then B receives a GIF

  @needs:streaming
  Scenario: A video plays before the whole of it is downloaded
    Given A has a chat with B
    When B sends a video of 20 MB
    Then A plays B's last video from its middle, with the bytes B sent
