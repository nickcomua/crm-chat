Feature: What a forum's topic list shows when topics move in it
  As the chat list (chat-list-order.feature): at its top it shows the topic
  that moves up; scrolled down, the topics being looked at stay.

  @needs:forums
  Scenario: A topic with a new message shows at the list's top, and moves no topic looked at
    Given A and B are in the forum "Test forum"
    And the forum "Test forum" has 40 more topics
    And A is online
    When A opens the forum "Test forum"
    Then the topic list shows "Topic 1", then "Topic 2" at its top
    When B sends "one" in the topic "Topic 30" of the forum "Test forum"
    Then the topic list shows "Topic 30", then "Topic 1" at its top
    When A scrolls the topic list down by 10 topics
    And B sends "two" in the topic "Topic 39" of the forum "Test forum"
    Then the topics on the screen stay where they are, with another one above them
    When B sends "three" in the topic cut by the list's top edge
    Then it goes, and the topics on the screen stay where they are
