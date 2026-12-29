# What other apps share into the Android app, the chats in Android's share
# menu, and photos picked in another app. The page runs in a browser that
# stands in for that app: the steps give it the calls MainActivity.kt has
# (integration/ui/steps/share-in.mjs), so Kotlin's side is not tried here.
@needs:scriptedPage
Feature: Sharing into the phone's app

  Background:
    Given A has a chat with B
    And A is online
    And A uses the phone's app

  Scenario: A shared link waits in the message field of the chat A picks
    When another app shares the text "https://example.org/a" with the title "A page"
    And A picks B in the share dialog
    Then the message field has "A page" and "https://example.org/a"
    And B has received nothing

  Scenario: A shared photo is shown before it goes
    When another app shares a photo
    And A picks B in the share dialog
    Then the photo waits in the preview
    And B has received nothing
    When A sends what is in the preview
    Then B gets the shared photo within 30 seconds

  Scenario: Ticked chats get it with a comment, once A presses Send
    When another app shares the text "for everyone"
    And A ticks B in the share dialog and writes "look"
    Then B has received nothing
    When A presses Send in the share dialog
    Then B gets the text "look" with "for everyone" within 30 seconds

  Scenario: A chat picked in the phone's own share menu opens at once
    Given B sends "hello"
    Then the phone's share menu has B
    When another app shares the text "right here" to B in the share menu
    Then the message field has "right here" and ""
    And B has received nothing

  Scenario: The share menu's chats are gone as soon as they are turned off
    Given B sends "hello"
    Then the phone's share menu has B
    When A sets the chats in the share menu to "Off"
    Then the phone's share menu has no chats

  Scenario: Chats for the share menu are chosen
    When A sets the chats in the share menu to "Chosen"
    Then the phone's share menu has no chats
    When A chooses B for the share menu
    Then the phone's share menu has B

  Scenario: A photo is picked in Google Photos
    When A picks a photo in Google Photos for B
    Then the photo waits in the preview
    And B has received nothing

  Scenario: A photo that does not come is said, and tried again
    When A picks a photo in Google Photos for B while the phone is offline
    Then A is told that the photo could not be fetched
    When the phone is online again and A tries again
    Then the photo waits in the preview
