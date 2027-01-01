Feature: Saving files to the device
  In the apps, Save puts the file whole in Downloads and says where; in
  the browser it is the page's download.

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open

  @shell:desktop @shell:android
  Scenario: The viewer's Save puts the photo in Downloads
    Given B sends a photo
    And A opens B's last photo
    When A chooses Save in the viewer
    Then Downloads has the photo, whole
    And a notice says where it was saved

  @shell:desktop @shell:android
  Scenario: A document saves whole to Downloads
    Given B sends a document
    When A saves B's last document
    Then Downloads has the document, whole
    And a notice says where it was saved

  @shell:desktop @shell:android @needs:largeFiles
  Scenario: A big document shows its progress ring and saves whole
    Given B sends a document of 70 MB
    When A saves B's last document
    Then B's last document shows a Downloading ring
    And Downloads has the document, whole, within 180 seconds

  @shell:web
  Scenario: In the browser a document is the page's download
    Given B sends a document
    When A saves B's last document
    Then the browser downloads the document, whole
