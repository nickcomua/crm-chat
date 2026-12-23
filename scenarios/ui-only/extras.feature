Feature: What some messages carry besides text and media
  A bot's buttons and keyboard, cards, checklists and long posts. B is the
  mock's bot here; no real one is asked, as nobody of the tests runs one.

  Background:
    Given A has a chat with B
    And A is online

  @needs:bots
  Scenario: A button tells the bot, and shows what it answers
    Given B sends "Which one?" with the button "Yes" that answers "Noted"
    And A has the chat with B open
    When A taps "Yes" under "Which one?"
    Then the bot says "Noted"
    And B was told of the button "Yes" once

  @needs:bots
  Scenario: A button that pays says it cannot be used
    Given B sends "The bill" with a button "Pay" that pays
    And A has the chat with B open
    When A taps "Pay" under "The bill"
    Then the page reads "Paying is not possible in this app"
    And B was told of no button

  @needs:bots
  Scenario: A button to a page asks before it leaves the app
    Given B sends "More here" with a button "Site" to "https://bots.example/start"
    And A has the chat with B open
    When A taps "Site" under "More here"
    Then A is asked whether to open "https://bots.example/start"

  @needs:runCommands
  Scenario: A bot's command is filled in and run
    Given B is a bot that bans the "user" it is given
    And A has the chat with B open
    When A begins the command "/ban" and picks it
    And A ends the command with "Ann"
    Then A sees "Done: /ban user:Ann" from B in the chat with B

  @needs:bots @needs:startBots
  Scenario: A bot is started, and its commands and keyboard are used
    Given B is a bot that says it does "I count apples"
    And A has the chat with B open
    Then the page reads "I count apples"
    When A taps Start
    Then B has "/start" exactly once
    When A opens the bot's commands and picks "/help"
    Then B has "/help" exactly once
    When B shows a keyboard with the keys "Red, Green"
    And A taps the key "Green"
    Then B has "Green" exactly once

  @needs:bots
  Scenario: An event is a card to say whether one comes
    Given B sends the event "Dinner" at "The old mill" with the answers "Going, Maybe"
    And A has the chat with B open
    Then A sees the card "Event: Dinner" that says "The old mill"
    When A taps "Going" under "Dinner"
    Then B was told of the button "Going" once

  Scenario: A gift, a bill and paid media are cards to look at
    Given B sends A a gift "Teddy bear", a bill "Two tickets" and paid media "Behind the scenes"
    And A has the chat with B open
    Then A sees the card "Gift: Teddy bear"
    And A sees the card "Bill: Two tickets"
    And A sees the card "Paid media: Behind the scenes" that says "50 Stars to unlock"
    And no card has a button to pay with

  Scenario: A shared story and a giveaway are cards to look at
    Given B sends A the story of "Ann" and a giveaway of "3 months of Premium"
    And A has the chat with B open
    Then A sees the card "Story: Ann"
    And A sees the card "Giveaway: Giveaway" that says "3 months of Premium"
    And no card has a button to pay with

  @needs:checklists
  Scenario: A ticks a task and adds one
    Given B sends a checklist "Trip" with the tasks "Tent, Map"
    And A has the chat with B open
    When A ticks "Tent" in the checklist "Trip"
    Then B sees "Tent" ticked in the checklist "Trip"
    When A adds the task "Water" to the checklist "Trip"
    Then B sees the task "Water" in the checklist "Trip"
    When B ticks "Map" in the checklist "Trip"
    Then the checklist "Trip" says "2 of 3 done"

  @needs:articles
  Scenario: A linked page is read in the app
    Given B sends "https://cards.example/article/apples"
    And A has the chat with B open
    When A chooses to read it here
    Then the article has "The first paragraph of the article"
    When A closes the article
    Then no article is open

  @needs:articles
  Scenario: A long post is read whole
    Given B sends a long post "All about apples" cut after its first lines
    And A has the chat with B open
    When A chooses to read the post
    Then the article has "The very last line"

  @needs:publicPosts
  Scenario: A post of a public channel is found
    Given B sends "harvest festival 8812" in the channel "Test channel"
    When A looks for public posts with "harvest festival 8812"
    Then A finds "harvest festival 8812" alone
