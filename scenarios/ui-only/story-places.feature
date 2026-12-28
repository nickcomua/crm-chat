@needs:stories
Feature: Where stories are
  No bar over the chat list unless A asks for one. Whoever has stories has a
  ring round their picture, coloured until A saw them, and their profile
  lists them (docs/plans/usability.md).

  Background:
    Given A has a chat with B
    And B has a story
    And A is online

  Scenario: A ring round the picture opens the stories, the row the chat
    Then B's picture in the chat list has a coloured ring
    And no bar of stories is above the chat list
    When A presses B's picture in the chat list
    Then B's stories are open, and no chat
    When A closes the stories
    And A watches B's stories
    Then B's picture in the chat list has a grey ring
    When A has the chat with B open
    And A presses the picture in the chat's header
    Then B's stories are open

  @needs:keyboard
  Scenario: The ring by the keyboard
    When A reaches B's picture in the chat list with the keyboard and presses Enter
    Then B's stories are open, and no chat

  Scenario: The bar, for those who want it
    When A turns the bar of stories on
    Then the bar of stories has B
    When A restarts the app
    Then the bar of stories has B
    When A turns the bar of stories off
    Then no bar of stories is above the chat list

  @needs:people
  Scenario: Someone's stories are in their profile
    When A opens the profile of the chat with B
    And A opens the first story in the profile
    Then B's stories are open
    When A closes the stories
    Then the profile of B shows

  @needs:people @needs:groups @needs:thirdAccount
  Scenario: The stories of someone A has no chat with
    Given C is in the group "Test group"
    And C sends "look at my story" in the group "Test group"
    When A presses the name over "look at my story" in the group "Test group"
    Then the profile of C shows
    When A opens the first story in the profile
    Then C's stories are open

  @needs:postStories
  Scenario: A's own stories are in the menu
    When A puts up the story "from the menu" for B
    Then no bar of stories is above the chat list
    And the menu leads to A's story "from the menu"

  @needs:storyNews
  Scenario: The ring comes and goes with the stories while the app runs
    Then B's picture in the chat list has a coloured ring
    When B takes all B's stories down
    Then B's picture in the chat list has no ring
    When B puts up a story
    Then B's picture in the chat list has a coloured ring
    When A watches B's stories
    Then B's picture in the chat list has a grey ring
    When B puts up a story
    Then B's picture in the chat list has a coloured ring

  @needs:storyNews
  Scenario: The ring goes as the last story runs out
    When B takes all B's stories down
    Then B's picture in the chat list has no ring
    When B puts up a story for 15 seconds
    Then B's picture in the chat list has a coloured ring
    And B's picture in the chat list has no ring once the story is over
