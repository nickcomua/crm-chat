Feature: Bios on the page
  A bio keeps its lines, emoji and links, shows once, and a long one shows
  its first lines until opened. The panel for A's own counts what the
  network takes and keeps what was written when the network says no.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: A bio's lines and links are kept
    Given B's bio is on 3 lines with the link "https://example.org/garden"
    When A opens the profile of the chat with B
    Then the profile shows the bio on 3 lines with the link "https://example.org/garden"

  Scenario: A long bio folds
    Given B's bio is 1200 characters without a space
    When A opens the profile of the chat with B
    Then the bio is folded and no wider than the profile
    When A presses "Show more" in the profile
    Then the bio is shown whole and no wider than the profile
    When A presses "Show less" in the profile
    Then the bio is folded and no wider than the profile

  @needs:ownBio
  Scenario: The network refuses a new bio
    Given the network refuses A's next bio
    When A writes the bio "Tea and maps" and saves it
    Then the page says the network said no
    And the bio field reads "Tea and maps"
    And B sees no bio of A
    When A saves the bio again
    Then B sees the bio "Tea and maps" of A
    And A's old bio is put back

  @needs:ownBio
  Scenario: A bio that does not fit cannot be saved
    When A writes a bio of 71 characters
    Then the bio panel reads "71 / 70" and does not save
    When A writes a bio of 70 characters
    Then the bio panel reads "70 / 70" and saves
