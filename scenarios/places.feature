Feature: Locations, live locations and contacts
  A sends and receives a point on the map, a named place, a live location
  that moves until it is stopped, and a contact. Every point is made up, and
  every number is from the range set aside for fiction.

  Background:
    Given A has a chat with B
    And A is online

  @needs:locations
  Scenario: Sending and receiving a location
    When B sends the location "10.2500, 20.5000"
    Then A sees B's location at "10.2500, 20.5000"
    When A sends the location "11.7500, 21.2500" to the chat with B
    Then B sees A's location at "11.7500, 21.2500"

  @needs:locations
  Scenario: Sending and receiving a named place
    When B sends the place "Old well" at "10.3500, 20.6000"
    Then A sees B's place "Old well" at "10.3500, 20.6000"
    When A sends the place "Test square" at "11.8500, 21.3500" to the chat with B
    Then B sees A's place "Test square" at "11.8500, 21.3500"

  @needs:liveLocations
  Scenario: A live location of B's moves until B stops it
    When B shares its live location "10.4000, 20.7000" for 15 minutes
    Then A sees B's live location at "10.4000, 20.7000"
    When B's live location moves to "10.4100, 20.7100"
    Then A sees B's live location at "10.4100, 20.7100" within 30 seconds
    When B stops sharing its live location
    Then A sees that B's live location ended within 30 seconds

  @needs:liveLocations
  Scenario: Sharing a live location, moving, and stopping it
    When A shares its live location "11.9000, 21.4000" in the chat with B for 15 minutes
    Then B sees A's live location at "11.9000, 21.4000"
    When A's live location moves to "11.9100, 21.4100"
    Then B sees A's live location at "11.9100, 21.4100" within 30 seconds
    When A stops sharing its live location
    Then B sees that A's live location ended within 30 seconds
    And A shares no live location

  @needs:contacts
  Scenario: Sending and receiving a contact
    When B sends the contact "C" with the number "+1 555 0103"
    Then A sees B's contact "C" with the number "+1 555 0103"
    When A sends the contact "B" with the number "+1 555 0102" to the chat with B
    Then B sees A's contact "B" with the number "+1 555 0102"
