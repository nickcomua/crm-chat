Feature: The music library
  Songs the person added themselves, kept on the device with playlists and
  a queue, played by the page's player and sent to any chat.

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open

  Scenario: The library starts empty, and a song from the device plays
    When A opens the music library
    Then the library is empty
    When A adds a song from the device to the library
    Then the library lists 1 song
    And the library says how much space it takes
    When A plays the library's first song
    Then the library's first song plays

  Scenario: A song of a message is kept, once
    Given B sends a music file
    When A adds B's music file to the library
    And A adds B's music file to the library
    And A opens the music library
    Then the library lists 1 song

  Scenario: The library is there after a restart
    When A opens the music library
    And A adds a song from the device to the library
    Then the library lists 1 song
    When A restarts the app
    And A opens the music library
    Then the library lists 1 song
    When A plays the library's first song
    Then the library's first song plays

  Scenario: Search and a playlist
    When A opens the music library
    And A adds a song from the device to the library
    And A searches the library for "nothing like it"
    Then the library lists 0 songs
    When A searches the library for ""
    And A makes the playlist "Evening" with the library's first song
    And A opens the playlist "Evening"
    Then the library lists 1 song

  Scenario: Only links to music services are taken
    When A opens the music library
    And A adds the link "https://example.com/song" to the library
    Then the library does not take the link

  @needs:files
  Scenario: A song goes to the chat from the attach menu
    When A opens the music library
    And A adds a song from the device to the library
    And A closes the music library
    And A chooses the library's first song in the attach menu
    And A presses Send in the preview
    Then A's last music file is marked sent within 60 seconds

  Scenario: A removed song is gone
    When A opens the music library
    And A adds a song from the device to the library
    And A removes the library's first song
    Then the library is empty
