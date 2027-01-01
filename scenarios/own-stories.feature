@needs:postStories
Feature: Stories of one's own
  A puts a story up for the people A picks. They see it until its day is
  over or A takes it down, and nobody else ever does.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: B sees A's story until A takes it down
    When A puts up the story "hello all" for B
    Then B sees A's story "hello all"
    When A takes A's story "hello all" down
    Then B does not see A's story "hello all"

  Scenario: A picture goes up as a story, with words under it
    When A puts up a photo with "from the hill" as a story for B
    Then B sees A's story "from the hill"
    When A takes A's story "from the hill" down
    Then B does not see A's story "from the hill"
