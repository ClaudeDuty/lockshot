# The gallery

Double-click the camera icon, or right-click it and choose **Gallery**, and type the password. The
[Preferences](preferences.md) can also give the gallery a shortcut.

## Locking

Closing the gallery's window locks it. It also locks by itself after some minutes without use (5, or
what you choose in the Preferences) and when the computer goes to sleep. The bar at the bottom shows
when it will lock.

Captures are kept even while the gallery is locked or closed.

## Browsing

Captures are grouped by day, the newest first. Each one shows its time and size. A small pencil marks
those that were [edited again](re-editing.md), and **New** marks those added since you last opened
the gallery.

| To | Do this |
| --- | --- |
| Select | Click. Ctrl adds or removes one, Shift selects a range, Ctrl+A selects all |
| Open | Double-click, or Enter |
| Change the size of the thumbnails | Ctrl with the mouse wheel |
| See more actions | Right-click |

Captures are numbered from the oldest. Deleting one renumbers the newer ones.

**Theme**, in the toolbar, follows Windows or keeps light or dark.

## What you can do with a capture

| Action | Shortcut | Notes |
| --- | --- | --- |
| **Open** | Enter | In a window of its own. Open several to compare |
| **Copy** | Ctrl+C | One capture at a time |
| **Export…** | Ctrl+S | For one, you choose the file. For several, a folder, and no file is overwritten |
| **Re-edit** | Ctrl+E | See [Re-editing a capture](re-editing.md) |
| **Versions…** | | In the right-click menu: the earlier versions of an edited capture |
| **Properties** | Alt+Enter | In the right-click menu: dates, size, monitors, annotations, versions |
| **Delete…** | Delete | Asks first. It cannot be undone |

Exported files are ordinary PNGs, **not encrypted**.

Deleting reaches this gallery only. Backups and older copies of its folder still have the capture.

## The viewer

Turn the mouse wheel to zoom around the cursor, and drag with the left button to move the picture.
The left and right arrow keys, or the buttons at the sides, go to the previous and next captures.
**Fit** and **100%** are in the toolbar, with Copy, Export, Re-edit and Delete.

## Several galleries

You can have as many galleries as you like, on any drive, each with its own name and password. One of
them is the active one, which receives new captures.

- **Choose which one receives captures:** in the camera icon's menu, under **Save Captures To**.
- **Open another one:** choose it in **Galleries**, in the toolbar. The current one locks, and the one
  you chose becomes the active one.
- **New Gallery…** creates one, and **Add Existing Gallery…** adds one from its folder, for example
  after copying it from another computer.
- **Remove from List…** only makes Lockshot forget the gallery. Its files stay where they are.

On the password screen, the same menu is under **Other Galleries**.

## Warnings

When it opens, the gallery checks that its files are as Lockshot left them.

| Warning | What it means |
| --- | --- |
| Captures were saved while the gallery was locked | Normal if you took them yourself. Adding a capture needs no password, so anyone who can write to the folder could have added one. Distrust a capture you do not recognize |
| A capture was changed on disk and is not shown | Its files are damaged, or someone changed them. A backup may still have it |
| A capture was removed outside Lockshot | Its files disappeared from the folder. This is shown once |
| A key of the gallery was changed on disk | The captures that depend on it cannot be read. Restore a backup |
| The algorithm or public key was changed on disk | Serious. Whoever did it may be able to read the captures taken since. Find out what happened before you use the gallery again, and restore a backup |
