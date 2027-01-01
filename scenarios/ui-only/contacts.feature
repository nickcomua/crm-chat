Feature: Contacts on this device, and finding them on a network

  The people the network knows are listed as they are. Other contacts come
  from a .vcf file (or the Android phone's address book,
  which only the phone itself can show) and stay on this device. A network
  is asked which of them it has only while its switch in Settings →
  Contacts is on, which it is not at first. Joining one person across
  networks needs accounts on two networks: web/src/addressBook.test.ts and
  crates/share's tests cover it.

  Background:
    Given A has a chat with B
    And A is online

  Scenario: Whom the network knows is in Contacts, with nothing imported
    Then the Contacts panel lists B on the network
    And a search in it for "nobody at all" says that there is nobody
    When A opens B in the Contacts panel
    Then the chat with B is open

  # C has no chat with A. Google Messages' list is the phone's own, which has
  # a switch: nothing of it shows before.
  Scenario: The network's own contact list is in Contacts
    Then the Contacts panel lists C only where the network has a contact list that needs no switch

  # Telegram and Discord say who is a bot. WhatsApp's bots here are businesses,
  # and it does not say so.
  @needs:bots
  Scenario: A bot is not among the contacts, where the network says it is one
    Given B is a bot that says it does "I count apples"
    Then the Contacts panel lists B only where the network does not call it a bot

  Scenario: Imported contacts are listed until they are forgotten
    When A imports the contacts "Ann Example" with the number "+1 555 0177" and "B's card" with the number "+1 555 0102"
    Then the Contacts panel lists "Ann Example" and "B's card"
    When A forgets the imported contacts
    Then the Contacts panel lists none of them

  # Nobody A's own lists know: only the network can say who has that number.
  @needs:matchContacts
  Scenario: No network is asked for the contacts until its switch is on
    Given A imports the contacts "Ann Example" with the number "+1 555 0177" and "Dana's card" with the number "+1 555 0104"
    Then the switch to find contacts on the network is off
    And the contact "Dana's card" is not found on the network
    When A lets the network look for its contacts
    Then the contact "Dana's card" is found on the network
    When A stops the network looking for its contacts
    Then the contact "Dana's card" is not found on the network
    When A forgets the imported contacts
    Then the Contacts panel lists none of them

  @needs:matchContacts
  Scenario: A contact found on the network opens the chat with B
    Given A has the contacts "B's card" with B's number and "Nobody" with the number "+1 555 0199"
    And A lets the network look for its contacts
    When A opens the contact "B's card" on the network
    Then the chat with B is open under the name "B's card"
