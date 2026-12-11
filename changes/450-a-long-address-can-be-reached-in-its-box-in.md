### Fixed

- **A long address can be reached in its box in right-to-left languages.** In Arabic, Persian, Hebrew and the other right-to-left languages, a one-line box whose text was longer than the box (an address in **Add batch download**, **Add URL**, **Save to**, Options' boxes) never scrolled: its end stayed out of sight, so **End**, the arrows or a click couldn't bring it into view and the end of the address couldn't be edited. The box now follows the caret, as in English ([#1403](https://github.com/anefzaoui/misterdownloadmanager/issues/1403)).
