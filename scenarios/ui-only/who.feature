Feature: A name or a picture opens the profile
  Wherever someone's name is, a press on it opens their profile: their
  chat's, or a page of their own when A has no chat with them. Back returns
  to where the name was, as it was left (docs/plans/usability.md).

  Background:
    Given A has a chat with B
    And A is online

  @needs:groups
  Scenario: The name over a message in a group
    Given B sends "who am I" in the group "Test group"
    When A presses the name over "who am I" in the group "Test group"
    Then the profile of B shows
    And the profile has no Back, only a cross
    When A closes the profile
    Then the profile is closed
    And the focus is on B's name

  @needs:groups @needs:keyboard
  Scenario: The same by the keyboard
    Given B sends "press me" in the group "Test group"
    And A has the group "Test group" open
    When A reaches B's name over "press me" with the keyboard and presses Enter
    Then the profile of B shows

  @needs:groups @needs:people @needs:thirdAccount
  Scenario: Someone A has no chat with has a page, and can be written to
    Given C is in the group "Test group"
    And C sends "we have not met" in the group "Test group"
    When A presses the name over "we have not met" in the group "Test group"
    Then the profile of C shows
    When A writes to them from the profile
    Then C's chat is open

  @needs:groupMembers
  Scenario: A member's profile, and back to the group's
    When A opens the profile of the group "Test group"
    And A presses B's name among the members
    Then the profile of B shows
    When A goes back from the profile
    Then its members are listed, A as "You" and B
    And the focus is on B's name

  @needs:whoReacted
  Scenario: Who reacted, and back to the list
    Given A sends "like it" to the chat with B
    And B reacts "👍" to "like it"
    When A opens who reacted to "like it"
    And A presses B's name in the list "Reactions"
    Then the profile of B shows
    When A goes back from the profile
    Then the list "Reactions" is there again

  @needs:polls @needs:groups
  Scenario: Who voted, and back to the list
    Given A and B are in the group "Test group"
    And A creates a multiple-answer poll "Tea?" with the options "Green, Black" in the group "Test group"
    When B votes "Black" in the poll "Tea?"
    And A votes "Green" in the poll "Tea?"
    And A opens who voted "Black" in the poll "Tea?"
    And A presses B's name in the list "Black"
    Then the profile of B shows
    When A goes back from the profile
    Then the list "Black" is there again

  @needs:serviceLines @needs:pinMessages
  Scenario: A line of what happened leads to who did it, and to the message
    Given A sends "pin and look" to the chat with B
    When B pins "pin and look"
    And A has the chat with B open
    And A presses B's name in the line "pinned a message"
    Then the profile of B shows
    When A closes the profile
    And A presses "pinned a message" in the line "pinned a message"
    Then "pin and look" shows highlighted in the chat with B

  @needs:groups
  Scenario: The author of the message a reply answers, from the menu
    Given B sends "ask me" in the group "Test group"
    And A has the group "Test group" open
    When A replies to "ask me" with "asked"
    And A chooses the profile of B in the menu of "asked"
    Then the profile of B shows

  Scenario: A chat's row opens the chat, and its menu the profile
    When A chooses View profile in the menu of the row of the chat with B
    Then the profile of B shows
    When A closes the profile
    Then the chat list shows

  @needs:matchContacts
  Scenario: Back to a long list, scrolled as it was
    Given A has 40 contacts and then "Zed's card" with B's number
    And A lets the network look for its contacts
    Then the contact "Zed's card" is found on the network as B
    When A opens the contact "Zed's card" far down the list
    And A presses B's account on the contact page
    Then the profile of B shows
    When A goes back from the profile
    Then the page of the contact "Zed's card" shows
    And the list of contacts is scrolled as it was

  @needs:stories
  Scenario: Whose story it is, and back to the story
    Given B has a story
    When A opens the story of B and presses B's name
    Then the profile of B shows
    When A goes back from the profile
    Then B's story waits, paused

  @needs:mentions @needs:groups
  Scenario: Somebody mentioned in a text
    Given B mentions A in the group "Test group" with "look at this"
    And A has the group "Test group" open
    When A presses the mention "@a" in "@a look at this"
    Then the profile of A shows
