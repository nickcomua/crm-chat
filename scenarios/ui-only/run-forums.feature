Feature: Making and running a forum, on the page
  What the shared scenarios cannot show: the question before a forum goes,
  who is asked it, and the posts of a topic made for them.

  Background:
    Given A has a chat with B
    And A is online

  @needs:runForums
  Scenario: A forum is deleted after a question that names it
    Given A has the forum "Den" made in the app
    When A asks to delete the forum "Den"
    Then A is asked about "Den" before it goes
    When A says yes to deleting the forum
    Then A has no forum "Den"

  @needs:runForums
  Scenario: A forum of someone else's cannot be deleted or run
    Given A and B are in the forum "Test forum"
    Then A is not offered to delete the forum "Test forum"
    And A is not offered a new topic in the forum "Test forum"

  @needs:runForums @needs:editChat
  Scenario: A forum and a group of its topics get other names
    Given A has the forum "Den" made in the app
    When A makes the group of topics "Rooms" in the forum "Den"
    And A renames the group of topics "Rooms" of the forum "Den" to "Halls"
    Then the forum "Den" has the group of topics "Halls"
    And the forum "Den" has no group of topics "Rooms"
    When A renames the forum "Den" to "Great den"
    Then the forum "Great den" is in A's list, and "Den" is not

  @needs:runForums @needs:startThreads
  Scenario: A post is written in a topic made for posts
    Given A has the forum "Den" made in the app
    When A makes the topic "ideas" for posts in the forum "Den"
    And A posts "First idea" with "what about tea" in the topic "ideas" of the forum "Den"
    Then the topic "ideas" of the forum "Den" lists the post "First idea"
