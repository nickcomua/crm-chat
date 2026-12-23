Feature: The page offers what the network can
  What needs something is skipped where a network lacks it (@needs). Here
  the page is looked at instead, on every network: a control is there when
  the network can, and is not when it cannot.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: Each control is there when the network can do it, and only then
    Given A sends "mine to look at" to the chat with B
    And A has the chat with B open
    Then the page offers what the network can, and nothing it cannot

  Scenario: So are stories, groups, stickers, albums and Send's menu
    Then stories, groups, stickers, albums and Send's menu are there where the network has them, and only there
