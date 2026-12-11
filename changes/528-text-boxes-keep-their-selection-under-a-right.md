### Fixed

- Text boxes keep their selection under a right-click, as Windows' boxes do: right-click the selected text (or anywhere in the box after **Select all**) and the menu's **Copy** and **Cut** take it. The right-click put the caret where it landed, so **Select all** then **Copy** copied nothing; a right-click away from the selection still moves the caret there ([#1084](https://github.com/anefzaoui/misterdownloadmanager/issues/1084)).
