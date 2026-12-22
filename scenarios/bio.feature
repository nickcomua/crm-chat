Feature: Bios
  What a person says about themself is in their profile, and what a group
  says about itself in its own. A changes and removes A's own bio, and B
  sees each change; one that is too long is refused and changes nothing.
  Every scenario puts back what was there.

  Background:
    Given A has a chat with B
    And A is online

  @needs:people @needs:ownBio
  Scenario: B's bio is in B's profile
    Given B's bio is "Tea, maps and a garden 🌱"
    Then the profile of the chat with B says "Tea, maps and a garden 🌱" within 90 seconds
    And B's old bio is put back

  @needs:people @needs:ownBio
  Scenario: A changes A's bio
    When A changes A's bio to "Rivers and old bridges"
    Then B sees the bio "Rivers and old bridges" of A within 90 seconds
    When A changes A's bio to "Only rivers now"
    Then B sees the bio "Only rivers now" of A within 90 seconds
    And A's old bio is put back

  @needs:people @needs:ownBio
  Scenario: A removes A's bio
    Given A changes A's bio to "Here for a moment"
    And B sees the bio "Here for a moment" of A within 90 seconds
    When A removes A's bio
    Then B sees no bio of A within 90 seconds
    And A's old bio is put back

  @needs:people @needs:ownBio
  Scenario: A bio that is too long changes nothing
    Given A changes A's bio to "Short enough"
    When A tries a bio one character too long
    Then A is told the bio is too long
    And A's bio is still "Short enough"
    And B sees the bio "Short enough" of A within 90 seconds
    And A's old bio is put back

  @needs:profile
  Scenario: A group's description is in its profile
    Given A and B are in the group "Test group"
    And the description of the group "Test group" is "Where the tests meet"
    Then the profile of the group "Test group" says "Where the tests meet" within 90 seconds
    And the old description of the group "Test group" is put back
