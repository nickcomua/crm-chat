@needs:matchContacts
Feature: Which of A's contacts are on the network

  A's contacts go to a network only where A switched that on for the
  account (Settings → Contacts, docs/plans/people.md). A contact with B's
  number is found as B; a made-up number is nobody's.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: A contact with B's number is found as B, a made-up one is not
    Given A has the contacts "B's card" with B's number and "Nobody" with the number "+1 555 0199"
    When A lets the network look for its contacts
    Then the contact "B's card" is found on the network as B
    And the contact "Nobody" is not found on the network
