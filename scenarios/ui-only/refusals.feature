Feature: What the network refuses
  The page shows an edit, a deletion or a reaction at once. When the
  network says no (too old, not allowed), what was there comes back, and
  the text of a message it will not take.

  Background:
    Given A has a chat with B
    And A is online
    And A sends "as it was" to the chat with B
    And "as it was" is marked sent within 10 seconds

  @needs:edit
  Scenario: A refused edit leaves the old text
    Given the network refuses A's next edit
    When A edits "as it was" to "changed"
    Then the page says the network said no
    And A has "as it was" exactly once in the chat with B
    And "changed" is not in the chat with B

  Scenario: A refused deletion leaves the message
    Given the network refuses A's next deletion
    When A deletes "as it was" as its Delete dialog offers
    Then the page says the network said no
    And A sees "as it was" from A in the chat with B
    And A has "as it was" exactly once in the chat with B

  Scenario: A refused reaction does not stay
    Given the network refuses A's next reaction
    When A reacts "👍" to "as it was"
    Then the page says the network said no
    And "as it was" shows no reactions

  Scenario: A message refused at once goes back in the field, not lost
    Given the network refuses A's next message at once
    When A types "not taken" and presses Enter
    Then the page says the network said no
    And the message field reads "not taken"
    And "not taken" is not in the chat with B
    When A presses Enter in the message field
    Then "not taken" is marked sent within 10 seconds
    And B has "not taken" exactly once

  @needs:photos
  Scenario: A photo refused at once stays, says so, and goes again
    Given the network refuses A's next message at once
    When A sends a small photo through the paper clip
    Then A's last photo is marked not sent
    And the page says the network said no
    When A chooses Retry under A's last photo
    Then A's last photo shows a still once sent
    And B has exactly one photo from A

  @needs:photos
  Scenario: A photo refused at once can be removed
    Given the network refuses A's next message at once
    When A sends a small photo through the paper clip
    Then A's last photo is marked not sent
    When A chooses Delete under A's last photo
    Then A has no photo in the chat with B
    When A restarts the app
    And A has the chat with B open
    Then A has no photo in the chat with B
