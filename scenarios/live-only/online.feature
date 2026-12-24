@only:instagram @needs:presence @needs:privacy
Feature: Online status of accounts that have it turned off
  Instagram tells nobody's to an account that does not show its own. It is
  turned on for A and for B here, and the last scenario puts it back as it
  was; the run does so at its end when a scenario failed before.

  A and B do not follow each other. Of such a person Instagram tells only when
  asked, and an app asks again every two and a half minutes, as the website
  does: a change shows here within 170 seconds, and nothing seen sooner says
  that there was none. An account that goes says so as it closes, and was no
  longer active when asked about 30 seconds later (2026-12-24); one whose
  connection only broke stayed active on Instagram for more than 150 seconds
  and less than 300.

  The log's "side 1" is A and "side 2" is B.

  Background:
    Given A has a chat with B
    And A is online
    And A and B show when they are online

  Scenario: B coming online and going offline shows here
    Given A has the chat with B open
    And 3 seconds pass
    When B comes online
    Then A sees B online within 170 seconds
    When B goes offline
    Then A sees B offline within 170 seconds

  Scenario: A online shows to B
    Given B comes online
    Then B sees A offline within 170 seconds
    When A has the chat with B open
    Then B sees A online within 170 seconds
    When A goes offline
    Then B sees A offline within 170 seconds

  @needs:ghost
  Scenario: In ghost mode A does not show online
    Given A turns ghost mode on
    When A has the chat with B open
    And 170 seconds pass
    Then B does not see A online
    And A and B show when they are online as before
