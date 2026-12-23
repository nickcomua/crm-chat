Feature: How a picture is sent
  A picture goes as it is, as a file with every byte kept, covered until a
  tap, or to be seen once or for some seconds only. B gets it that way.

  Background:
    Given A has a chat with B
    And A is online

  @needs:pictureFiles
  Scenario: A photo sent as a file keeps every byte
    When A sends a photo as a file to the chat with B
    Then B receives A's photo as a file, with the bytes A sent within 60 seconds

  @needs:mediaCover
  Scenario: A photo is covered until it is tapped
    When A sends a covered photo to the chat with B
    Then B sees A's photo covered within 60 seconds

  @needs:viewOnce
  Scenario: A photo that can be seen once
    When A sends a view-once photo to the chat with B
    Then B sees that A's photo can be seen once within 60 seconds

  @needs:mediaTimer
  Scenario: A photo that goes some seconds after it is opened
    When A sends a photo to the chat with B that goes 10 seconds after opening
    Then B sees that A's photo goes 10 seconds after opening within 60 seconds

  @needs:linkCard
  Scenario: A link goes with its card
    When A sends "see https://telegram.org/faq" to the chat with B
    Then B receives "see https://telegram.org/faq" with a link card

  @needs:linkCard
  Scenario: A link goes without its card
    When A sends "no card https://telegram.org/faq" to the chat with B without a link card
    Then B receives "no card https://telegram.org/faq" without a link card

  @needs:linkCardLayout
  Scenario: A link's card goes above the text
    When A sends "card on top https://telegram.org/faq" to the chat with B with the link card above
    Then B receives "card on top https://telegram.org/faq" with the link card above

  @needs:linkCardLayout
  Scenario: A link's card is big or small
    When A sends "big card https://en.wikipedia.org/wiki/Apple" to the chat with B with a big link card
    Then B receives "big card https://en.wikipedia.org/wiki/Apple" with a big link card
    When A sends "small card https://telegram.org/blog/folders" to the chat with B with a small link card
    Then B receives "small card https://telegram.org/blog/folders" with a small link card

  @needs:articles
  Scenario: A page behind a link is read in the app
    When A sends "worth reading https://telegram.org/blog/folders" to the chat with B
    Then A reads the page of "worth reading https://telegram.org/blog/folders" in the app

  @needs:replaceMedia
  Scenario: Another picture takes a sent one's place
    Given A sends a photo to the chat with B
    When A puts another picture in place of A's last photo
    Then B sees another picture in place of A's photo within 60 seconds

  @needs:readBy
  Scenario: A sees who read a message
    Given A sends "read by whom" to the chat with B
    When B reads the chat with A
    Then A sees that B read "read by whom"

  @needs:readBy @needs:groupAdmin
  Scenario: A sees who read a message in a group
    Given A makes a group "Read by all" with B
    When A sends "who has seen it" to the group "Read by all"
    Then B receives "who has seen it" in the group "Read by all"
    When B reads the group "Read by all"
    Then A sees that B read "who has seen it"

  @needs:starMessages
  Scenario: A starred message is in the list until its star is taken off
    Given B sends "worth a star"
    When A stars "worth a star"
    Then A's starred messages have "worth a star"
    When A takes the star off "worth a star"
    Then A's starred messages do not have "worth a star"

  @needs:messageEffects
  Scenario: A message with an effect
    When A sends "with fireworks" to the chat with B with an effect
    Then B receives "with fireworks" with an effect

  @needs:messageEffects
  Scenario: A reaction plays its animation
    Given B sends "we won"
    When A reacts "👍" to "we won"
    Then the animation of the reaction "👍" plays for A

  @needs:dice
  Scenario: A die falls the same for both
    When A throws a die in the chat with B
    Then A and B see the same number on the die within 20 seconds
