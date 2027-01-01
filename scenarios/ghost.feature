@needs:ghost
Feature: Ghost mode
  With ghost mode on, A reads and plays here without telling B: no read
  marks, no played marks, no typing, and A does not show online. Off, all
  of it is told again.

  Background:
    Given A has a chat with B
    And A is online
    And A turns ghost mode on

  @needs:readReceipts
  Scenario: Reading in ghost mode leaves the message unread for B
    Given B sends "ghost read"
    When A reads the chat with B
    Then the chat with B shows 0 unread
    And B sees "ghost read" unread

  @needs:privateReading
  Scenario: What is read in ghost mode is read for A, until the next message
    Given B sends "read for me"
    And the chat with B shows 1 unread
    When A reads the chat with B
    Then the chat with B shows 0 unread
    When B sends "after that"
    Then the chat with B shows 1 unread

  @needs:readReceipts
  Scenario: Turning ghost mode off reads as usual again
    Given B sends "ghost off"
    When A turns ghost mode off
    And A reads the chat with B
    Then B sees "ghost off" read within 15 seconds

  @needs:readReceipts
  Scenario: Ghost mode with one person, off for everyone else
    Given A turns ghost mode off
    And A always uses ghost mode with B
    And B sends "for one person"
    When A reads the chat with B
    Then the chat with B shows 0 unread
    And B sees "for one person" unread

  @needs:readReceipts
  Scenario: Never with a person goes before ghost mode in Settings
    Given A never uses ghost mode with B
    And B sends "told all the same"
    When A reads the chat with B
    Then B sees "told all the same" read within 15 seconds

  @needs:readReceipts
  Scenario: The chat's own switch goes before Never with the person and before Settings
    Given A never uses ghost mode with B
    And A turns ghost mode on in the chat with B
    And B sends "this chat only"
    When A reads the chat with B
    Then the chat with B shows 0 unread
    And B sees "this chat only" unread
    When A turns ghost mode off
    And A reads the chat with B
    Then B sees "this chat only" unread
    When A turns ghost mode off in the chat with B
    And B sends "and told again"
    And A reads the chat with B
    Then B sees "and told again" read within 15 seconds

  @needs:typing
  Scenario: Typing shows to a person ghost mode is never on with, but not in a chat it is on in
    Given A never uses ghost mode with B
    And A has the chat with B open
    And B comes online
    And 3 seconds pass
    When A starts typing in the chat with B
    Then B sees A typing within 3 seconds
    When A stops typing in the chat with B
    Then B no longer sees A typing within 8 seconds
    When A turns ghost mode on in the chat with B
    And A starts typing in the chat with B
    And A stops typing in the chat with B
    Then B sees no activity from A

  @needs:typing
  Scenario: Typing to a person whom ghost mode is always on with shows nothing
    Given A turns ghost mode off
    And A always uses ghost mode with B
    When A starts typing in the chat with B
    And A stops typing in the chat with B
    Then B sees no activity from A

  @needs:listened @needs:voice
  Scenario: Playing a voice message in ghost mode leaves it unplayed for B
    Given B sends a voice message
    When A plays B's last voice message
    Then B sees B's last voice message not played

  @needs:listened @needs:roundVideo
  Scenario: Watching a round video message in ghost mode leaves it unwatched for B
    Given B sends a round video message
    When A plays B's last round video message
    Then B sees B's last round video message not played

  @needs:typing
  Scenario: Typing in ghost mode shows nothing to B, not even a stop
    When A starts typing in the chat with B
    And A stops typing in the chat with B
    Then B sees no activity from A

  @needs:presence
  Scenario: In ghost mode A does not show online
    When A has the chat with B open
    Then B does not see A online

  @needs:presence
  Scenario: Sending in ghost mode does not leave A online
    When A sends "ghost sent" to the chat with B
    Then B receives "ghost sent"
    And B sees A offline within 15 seconds

  @needs:presence @needs:hideOnline
  Scenario: The person ghost mode is always on with does not see A online
    Given A turns ghost mode off
    And A always uses ghost mode with B
    And B comes online
    When A has the chat with B open
    Then B does not see A online

  @needs:presence @needs:hideOnline
  Scenario: A shows online again to a person whom ghost mode is never on with
    Given A turns ghost mode off
    And A always uses ghost mode with B
    And A never uses ghost mode with B
    And B comes online
    When A has the chat with B open
    Then B sees A online within 15 seconds

  @needs:secretMedia
  Scenario: A view-once photo is not opened in ghost mode
    Given B sends a view-once photo
    When A opens B's last view-once photo
    Then B does not see B's last view-once photo opened
