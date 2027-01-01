Feature: Profile photos and posts
  Someone's profile photos, large, and the posts on their profile, each
  opened as a message's media is. A post can be sent into a chat as its
  link. A adds photos to its own profile and to a group it made, and
  deletes them again; B sees each change.

  Background:
    Given A has a chat with B
    And A is online

  @needs:profilePhotos
  Scenario: A sees B's profile photos
    Given B has a profile photo
    When A opens the profile photos of the chat with B
    Then A sees B's profile photos

  @needs:profilePhotos @needs:ownPhotos
  Scenario: The chat list shows the photos of people and groups
    Given B has a profile photo
    And A and B are in the group "Test group"
    Then the chat with B has a photo in the chat list
    When A adds a photo to the group "Test group"
    Then the group "Test group" has a photo in the chat list
    When A deletes the new photo of the group "Test group"
    Then B no longer sees the new photo of the group "Test group"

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

  @needs:ownPhotos
  Scenario: A adds a profile photo and deletes it
    When A adds a profile photo
    Then B sees A's new profile photo
    When A deletes A's new profile photo
    Then B no longer sees A's new profile photo

  @needs:ownPhotos
  Scenario: A adds a photo to a group and deletes it
    Given A and B are in the group "Test group"
    When A adds a photo to the group "Test group"
    Then B sees the new photo of the group "Test group"
    When A deletes the new photo of the group "Test group"
    Then B no longer sees the new photo of the group "Test group"
