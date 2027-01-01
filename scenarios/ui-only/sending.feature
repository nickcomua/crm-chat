Feature: A message the network refuses
  The mock says no, which a real network cannot be asked to: the message
  stays, once, marked failed, until A sends it again or deletes it. Where the network says no as an
  error of the send (Messenger, Instagram, Discord), refusals.feature has it.

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open
    And the network refuses A's next message

  @needs:failedSends
  Scenario: A refused message is marked failed, not sending for ever
    When A types "refused" and presses Enter
    Then "refused" is marked failed
    And A has "refused" exactly once in the chat with B
    And B does not have "refused"

  @needs:failedSends @needs:resend
  Scenario: Retry sends a refused message once
    Given A types "try again" and presses Enter
    And "try again" is marked failed
    When A chooses Retry under "try again"
    Then "try again" is marked sent within 10 seconds
    And A has "try again" exactly once in the chat with B
    And B has "try again" exactly once

  @needs:failedSends @needs:resend
  Scenario: A refused message can be refused again
    Given A types "twice no" and presses Enter
    And "twice no" is marked failed
    And the network refuses A's next message
    When A chooses Retry under "twice no"
    Then "twice no" is marked failed
    And A has "twice no" exactly once in the chat with B

  @needs:failedSends
  Scenario: Delete takes a refused message away for good
    Given A types "never mind" and presses Enter
    And "never mind" is marked failed
    When A chooses Delete under "never mind"
    Then "never mind" is not in the chat with B
    When A restarts the app
    Then "never mind" is not in the chat with B

  @needs:failedSends
  Scenario: A refused message is still marked failed after a restart
    Given A types "kept no" and presses Enter
    And "kept no" is marked failed
    When A restarts the app
    And A has the chat with B open
    Then "kept no" is marked failed
    And A has "kept no" exactly once in the chat with B
