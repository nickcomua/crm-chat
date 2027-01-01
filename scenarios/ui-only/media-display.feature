Feature: How media shows in the thread

  Background:
    Given A has a chat with B
    And A is online
    And A has the chat with B open

  Scenario: A photo bubble has no frame
    When B sends a photo
    Then B's last photo has loaded
    And its bubble has no padding

  Scenario: A long caption wraps under its photo
    When B sends a photo with the caption "A caption much longer than the photo above it is wide, which goes on under it for some lines"
    Then B's last photo fills its bubble from side to side

  Scenario: A round video message has a clean round edge
    When B sends a round video message
    Then no pixel at the circle's edge differs by more than 60 from the video's colour

  @needs:photos
  Scenario Outline: A sent <kind> shows at once, with upload progress, then a still
    When A sends a <kind> through the paper clip
    Then A's last <kind> shows at once while uploading
    And A's last <kind> shows upload progress
    And A's last <kind> shows a still once sent

    Examples:
      | kind  |
      | photo |
      | video |

  Scenario: The attach menu has what the network takes, and nothing else
    When A opens the attach menu
    Then the attach menu has photos, a camera, files and music only where the network takes them

  @needs:files
  Scenario: The attach menu's File opens the file picker, several files allowed
    When A opens the attach menu
    Then the attach menu offers "File, Location"
    When A chooses File from the attach menu
    Then the file picker opens, allowing several files

  @needs:photos
  Scenario: Picked files wait with a caption until Send
    When A picks 2 photos and types the caption "from the trip"
    Then the preview shows 2 photos to send
    When A removes the first photo from the preview
    Then the preview shows 1 photo to send
    When A presses Send in the preview
    Then A's sent photo shows with the text "from the trip"

  @shell:desktop @shell:web @needs:photos
  Scenario: A pasted picture waits like a picked one
    When A types "from the clipboard" with no field focused
    And A pastes a picture into the page
    Then the preview shows 1 photo to send
    When A presses Send in the preview
    Then A's sent photo shows with the text "from the clipboard"

  @needs:photos
  Scenario: Cancel in the preview sends nothing and keeps the caption
    When A picks 2 photos and types the caption "not yet"
    And A presses Cancel in the preview
    Then nothing is sent
    And the message field reads "not yet"

  Scenario: Escape closes the attach menu
    When A opens the attach menu
    And A presses Escape
    Then the attach menu is closed

 
  @needs:photos
  @needs:profile
  Scenario: A GIF the network sent no still of shows in the profile's GIFs tab
    Given B has sent a GIF with no still
    When A opens the profile of the chat with B
    Then the profile's GIFs tab shows each GIF's picture

  Scenario: A sent GIF shows
    When A sends a GIF through the paper clip
    Then A's last GIF shows

  # An answer that came at that very moment emptied the input: nothing was
  # sent, and nothing said so.
  @needs:photos
  Scenario: A file chosen as the page redraws is not lost
    When A sends a GIF through the paper clip while the page redraws
    Then A's last GIF shows

  # WebKitGTK can freeze the whole page here (web/src/webKitGtk.ts, looping).
  @shell:desktop
  Scenario: A chat full of GIFs scrolls while more arrive, and the page never freezes
    Given B has sent 24 short GIFs
    When A scrolls up and down the chat for 90 seconds while B sends more GIFs, and the page answers all along
    Then B's last GIF plays, and starts again each time it ends

  @needs:secretMedia
  Scenario: A view-once photo shows like any photo, unblurred, with Open
    When B sends a view-once photo
    Then B's last view-once photo shows unblurred, with an Open button
    When A taps Open
    Then a countdown shows

  @needs:savedMessages
  Scenario: A's own notes have a bookmark and no last-seen line
    When A opens A's own notes
    Then its avatar is a bookmark, not a photo or a letter
    And its header has no last-seen line
