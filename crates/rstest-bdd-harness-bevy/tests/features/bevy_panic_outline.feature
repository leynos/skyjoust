Feature: Outline failures retain their scenario identity

  Scenario Outline: A failing row retains its own payload
    Given a fresh headless app for row <row>
    When row <row> fails with marker <marker>
    Then the row has not reached the final step

    Examples:
      | row | marker      |
      | 1   | outline-one |
      | 2   | outline-two |

  Scenario: A successful invocation starts with clean state
    Given a fresh headless app for row 3
    When the app advances once
    Then the toy counter is 1
