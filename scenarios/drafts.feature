Feature: Drafts
  Text A typed and did not send stays with its chat, across a restart and
  on A's other devices, and goes once sent.

  Background:
    Given A has a chat with B
    And A is online

  @needs:draftSync
  Scenario: A draft stays with its chat across a restart
    When A sets the draft "half written" in the chat with B
    Then the chat with B has the draft "half written"
    When A restarts the app
    Then the chat with B has the draft "half written"

  Scenario: Sending the draft clears it
    Given A sets the draft "send me later" in the chat with B
    When A sends "send me later" to the chat with B
    Then the chat with B has no draft
    And B receives "send me later"

  @needs:draftSync @needs:secondSession
  Scenario: A draft reaches A's other devices, both ways
    When A sets the draft "draft here" in the chat with B
    Then A elsewhere sees the draft "draft here" in the chat with B
    When A elsewhere sets the draft "draft there" in the chat with B
    Then the chat with B has the draft "draft there" within 15 seconds
