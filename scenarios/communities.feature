@needs:groups @needs:groupAdmin @needs:communities
Feature: Communities
  Groups kept together under one name. People reach the other groups of a
  community from any group of it.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: A makes a community of a group, adds to it, and ends it
    When A makes a group "Roof beams" with B
    And A makes the community "Test roof" of the group "Roof beams"
    Then the group "Roof beams" is in the community "Test roof"
    When A makes the group "Roof tiles" in the community of the group "Roof beams"
    Then the community of the group "Roof beams" has the group "Roof tiles"
    When A takes the group "Roof tiles" out of its community
    Then the group "Roof tiles" is in no community
    When A puts the group "Roof tiles" into the community "Test roof"
    Then the group "Roof tiles" is in the community "Test roof"
    When A ends the community of the group "Roof tiles"
    Then the group "Roof beams" is in no community
    And the group "Roof tiles" is in no community

  Scenario: A joins another group of a community it is in
    Given B has the community "Test house" with A in the group "House hall" and not in the group "House attic"
    Then the group "House hall" is in the community "Test house"
    When A joins the group "House attic" from the community of the group "House hall"
    Then the group "House attic" is in the chat list
    When B ends the community of the group "House hall"
    Then the group "House hall" is in no community
