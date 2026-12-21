Feature: Profile photos and posts
  Someone's profile photos, large, and the posts on their profile, each
  opened as a message's media is. A post can be sent into a chat as its
  link.

  Background:
    Given A has a chat with B
    And A is online

  @needs:profilePhotos
  Scenario: A sees B's profile photos
    When A opens the profile photos of the chat with B
    Then A sees B's profile photos

  @needs:posts
  Scenario: A sees B's posts
    Given B has posts
    When A opens B's posts
    Then A sees B's posts

  @needs:posts
  Scenario: A sends B's post to a chat
    Given B has posts
    And A and B are in the group "Test group"
    When A sends B's newest post to the group "Test group"
    Then B receives the link of B's newest post in the group "Test group"
