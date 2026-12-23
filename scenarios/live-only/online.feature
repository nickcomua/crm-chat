@only:instagram @needs:presence @needs:privacy
Feature: Online status of accounts that have it turned off
  Instagram tells nobody's to an account that does not show its own. It is
  turned on for A and for B here, and the last scenario puts it back as it
  was; the run does so at its end when a scenario failed before.

  Background:
    Given A has a chat with B
    And A is online
    And A and B show when they are online

  Scenario: B coming online and going offline shows here
    Given A has the chat with B open
    And 3 seconds pass
    When B comes online
    Then A sees B online within 60 seconds
    When B goes offline
    Then A sees B offline within 90 seconds

  Scenario: A online shows to B
    Given B comes online
    And 3 seconds pass
    When A has the chat with B open
    Then B sees A online within 60 seconds
    When A goes offline
    Then B sees A offline within 90 seconds

  @needs:ghost
  Scenario: In ghost mode A does not show online
    Given A turns ghost mode on
    When A has the chat with B open
    Then B does not see A online
    And A and B show when they are online as before
