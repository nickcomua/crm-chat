# "Paste a session": the cookies the person copied from their own browser.
# A second mock network stands in for LinkedIn (Instagram, Messenger and TikTok
# log in with modules of their own, desktop/src/paste_login.rs); A's session is
# `mock_session` and `mock_user` (crates/mock-network/src/network.rs).
@shell:desktop
Feature: Logging in with a pasted session

  Background:
    Given A also uses LinkedIn
    And A is online
    When A chooses to paste a LinkedIn session

  @needs:loginKeys
  Scenario: A pasted session logs in, and one already here is renewed
    Then the page warns that a session gives full access
    When A pastes the session's cookies
    Then a note says "This account was already added; its login was renewed."
    And Accounts lists A 2 times, connected

  @needs:loginKeys
  Scenario: A paste without a cookie the network needs says which
    When A pastes the session without "mock_user"
    Then the login says "Missing or expired: mock_user."
    And nothing pasted is left in the page

  @needs:loginKeys
  Scenario: A session the network refuses is not kept
    When A pastes a session that has ended
    Then the login says "did not accept this session"
    And nothing pasted is left in the page
