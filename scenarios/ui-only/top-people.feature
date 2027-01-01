Feature: The people A writes to most

  Background:
    Given A has a chat with B
    And A is online

  @needs:topPeople @needs:groupAdmin
  Scenario: They come first when a group is made
    Given A sends "one more" to the chat with B
    When A begins a new group
    Then it offers B as one A writes to most
