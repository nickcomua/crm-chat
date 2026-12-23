@needs:polls
Feature: Polls and quizzes
  A votes in B's poll and sees B's vote live, takes a vote back, answers a
  quiz, and makes and closes its own poll.

  Background:
    Given A has a chat with B
    And A is online

  # Telegram takes polls in groups, channels and Saved Messages, not in a
  # private chat with a person, so B sends its polls in a group with A.
  @needs:groups
  Scenario: Voting in B's poll, seeing B's vote, and taking the vote back
    Given A and B are in the group "Test group"
    And B sends a poll "Colour?" with the options "Red, Green, Blue" in the group "Test group"
    Then the poll "Colour?" shows 0 votes
    When A votes "Green" in the poll "Colour?"
    Then the poll "Colour?" shows 1 vote
    And the poll "Colour?" shows "Green" at 100%
    And B sees A's vote for "Green" in the poll "Colour?"
    When B votes "Blue" in the poll "Colour?"
    Then the poll "Colour?" shows 2 votes within 15 seconds
    And the poll "Colour?" shows "Green" at 50%
    And the poll "Colour?" shows "Blue" at 50%
    When A takes back its vote in the poll "Colour?"
    Then the poll "Colour?" shows 1 vote
    And the poll "Colour?" has no vote from A

  @needs:groups @needs:quizzes
  Scenario: Answering a quiz wrongly
    Given A and B are in the group "Test group"
    And B sends a quiz "Sky?" with the options "Red, Blue", the right one "Blue", in the group "Test group"
    When A votes "Red" in the poll "Sky?"
    Then the quiz "Sky?" marks "Red" wrong and "Blue" right
    And A cannot take back its vote in the poll "Sky?"

  @needs:groups @needs:explainQuizzes
  Scenario: A quiz explains its answer once it was given
    Given A and B are in the group "Test group"
    And B sends a quiz "Sea?" with the options "Red, Blue", the right one "Blue", explained "Rayleigh scattering", in the group "Test group"
    When A votes "Blue" in the poll "Sea?"
    Then the quiz "Sea?" shows the explanation "Rayleigh scattering"

  @needs:groups @needs:quizzes
  Scenario: Making a quiz
    Given A and B are in the group "Test group"
    When A creates a quiz "Grass?" with the options "Pink, Green", the right one "Green", in the group "Test group"
    Then B receives the poll "Grass?" with the options "Pink, Green"
    When A votes "Pink" in the poll "Grass?"
    Then the quiz "Grass?" marks "Pink" wrong and "Green" right

  @needs:groups
  Scenario: Making a multiple-answer poll and voting twice
    Given A and B are in the group "Test group"
    When A creates a multiple-answer poll "Lunch?" with the options "Soup, Salad, Pie" in the group "Test group"
    Then B receives the poll "Lunch?" with the options "Soup, Salad, Pie"
    When A votes "Soup" and "Salad" in the poll "Lunch?"
    Then the poll "Lunch?" shows 1 vote
    And the poll "Lunch?" shows "Soup" at 100%
    And the poll "Lunch?" shows "Salad" at 100%

  @needs:groups @needs:closePolls
  Scenario: Closing its own poll
    Given A and B are in the group "Test group"
    And A creates a multiple-answer poll "Dinner?" with the options "Rice, Beans" in the group "Test group"
    When A closes the poll "Dinner?"
    Then the poll "Dinner?" is closed
    And B sees the poll "Dinner?" closed

  @needs:groups @needs:openPolls
  Scenario: Adding an option to a poll that takes them
    Given A and B are in the group "Test group"
    And B sends a poll "Where to?" with the options "Sea, Hills" that others may add to in the group "Test group"
    When A adds the option "Forest" to the poll "Where to?"
    Then B sees the option "Forest" in the poll "Where to?"

  @needs:groups @needs:pollPhotos
  Scenario: A poll with pictures
    Given A and B are in the group "Test group"
    When A creates a poll "Which one?" with a picture, and one for each of the options "Left, Right", in the group "Test group"
    Then B sees a picture for the poll "Which one?" and for each of its options within 60 seconds

  @needs:groups
  Scenario: Seeing who voted
    Given A and B are in the group "Test group"
    And A creates a multiple-answer poll "Tea?" with the options "Green, Black" in the group "Test group"
    When B votes "Black" in the poll "Tea?"
    And A votes "Green" in the poll "Tea?"
    Then A sees that B voted "Black" in the poll "Tea?"
