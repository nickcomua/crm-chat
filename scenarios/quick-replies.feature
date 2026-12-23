@needs:quickReplies
Feature: Quick replies
  Words one sends often are kept under a short name. "/" and the name put them
  into a message.

  Scenario: A quick reply is kept, changed, sent and deleted
    Given A has a chat with B
    And A is online
    When A keeps the quick reply "testhours" with "we open at nine"
    Then A has the quick reply "testhours" with "we open at nine"
    When A keeps the quick reply "testhours" with "we open at ten"
    Then A has the quick reply "testhours" with "we open at ten"
    When A sends the quick reply "testhours" to the chat with B
    Then B receives "we open at ten" within 10 seconds
    When A deletes the quick reply "testhours"
    Then A has no quick reply "testhours"
