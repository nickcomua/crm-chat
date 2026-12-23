Feature: Proxies and encrypted chats
  A proxy is a network's own: once one is chosen, that network is reached
  through it or not at all. A secret chat has a key two people can compare.

  Background:
    Given A has a chat with B
    And A is online

  @needs:proxy
  Scenario: A proxy is tried, used, and left only after a question
    When A adds the proxy "192.0.2.1" with the port "1080"
    Then the proxy "192.0.2.1:1080" is in use
    When A tries the proxy "192.0.2.1:1080"
    Then the proxies say it answers
    Given the proxy "192.0.2.1" answers no more
    When A tries the proxy "192.0.2.1:1080"
    Then the proxies say "The proxy does not answer"
    When A chooses no proxy, and says no
    Then the proxy "192.0.2.1:1080" is in use
    When A chooses no proxy, and says yes
    Then no proxy is in use

  @needs:proxy
  Scenario: Nothing goes past a proxy that does not answer
    Given A adds the proxy "192.0.2.1" with the port "1080"
    And the proxy "192.0.2.1" answers no more
    And A closes the proxies
    When A sends "Through or not at all" to the chat with B
    Then B does not have "Through or not at all"
    Given the proxy "192.0.2.1" answers again
    Then B receives "Through or not at all"

  @needs:proxy
  Scenario: A name is looked up only once A says so
    When A writes the proxy "proxy.example.org" with the port "1080"
    And A looks its address up
    Then the proxy's address reads "192.0.2.7"

  @needs:secretChats @needs:chatKeys
  Scenario: A secret chat has a key, and ends for good
    Given A has the chat with B open
    When A starts a secret chat with B
    Then the open chat has a key to compare
    When A ends the secret chat
    Then the open chat says it was ended
