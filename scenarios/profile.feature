@needs:profile
Feature: A chat's shared media
  A chat's profile lists what was shared in it by kind: photos and videos,
  files, voice messages, links.

  Background:
    Given A has a chat with B
    And A is online

 
  Scenario: A photo is in the chat's shared media
    When B sends a photo
    Then the shared media of the chat with B include B's last photo

 
  Scenario: A document is in the chat's shared files
    When B sends a document
    Then the shared files of the chat with B include B's last document

  @needs:voice
  Scenario: A voice message is in the chat's shared voice messages
    When B sends a voice message
    Then the shared voice messages of the chat with B include B's last voice message

  Scenario: A link is in the chat's shared links
    When B sends "see https://example.org/crm-chat-link"
    Then the shared links of the chat with B include "https://example.org/crm-chat-link"
