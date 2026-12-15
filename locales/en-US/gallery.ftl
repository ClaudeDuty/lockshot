gallery-window-title = Lockshot Gallery
gallery-open-failed = Lockshot could not open the gallery window.
gallery-key-changed = The capture was not stored: the gallery's key was changed on disk since it was last unlocked, so whoever changed it could read new captures. Open the gallery to see the alert.
gallery-changed-elsewhere = Another copy of Lockshot changed this gallery's keys after it was opened here, for example by changing the master key. Nothing was saved. The gallery locks now, and you open it again with its current password.
gallery-not-stored = The capture could not be stored in the gallery.
gallery-none-to-store = The capture was not stored, because there is no gallery yet. Open the gallery to create one?

## First gallery

gallery-create-heading = Create your gallery
gallery-create-intro = Copied and saved captures are kept here, encrypted. Choose a name, a place and a password.
gallery-name-label = Name
gallery-folder-label = Place
gallery-folder-choose = Choose Folder…
gallery-folder-none = No place chosen yet.
gallery-folder-dialog-title = Choose Where to Create the Gallery
# $path: the new gallery's own folder, inside the chosen place and named after it.
gallery-destination = The gallery gets a folder of its own: { $path }
gallery-password-label = Password
gallery-password-again-label = Repeat the password
gallery-password-warning = There is no way to recover a lost password: without it, the gallery cannot be read by anyone, not even by you.
gallery-create-button = Create Gallery
gallery-creating = Creating the gallery…
gallery-error-passwords-differ = The two passwords are not the same.
gallery-error-name = The name needs 1 to 100 characters.
gallery-error-folder-not-empty = This folder already holds other files. Choose an empty or new folder.
gallery-error-folder-taken = The folder { $path } already exists and holds other files. Choose another name or another place.

## Unlocking

gallery-unlock-intro = Enter the password to open the gallery.
gallery-unlock-button = Unlock
gallery-unlocking = Unlocking…
gallery-error-wrong-password = The password is not correct.
gallery-error-open-failed = The gallery could not be opened.
# $minutes: the lock time chosen in the Preferences.
gallery-auto-lock-note = { $minutes ->
    [one] The gallery locks itself after 1 minute without use and when the computer goes to sleep.
   *[other] The gallery locks itself after { $minutes } minutes without use and when the computer goes to sleep.
}
gallery-unlock-unavailable = The drive this gallery is on is not connected. Connect it and try again.
gallery-unlock-missing = The folder of this gallery was not found. It may have been moved or deleted. If it is on a drive that is not connected, connect it and try again. Otherwise, you can create the gallery again in the same place.
gallery-try-again = Try Again
gallery-recreate-button = Create It Again
gallery-recreate-heading = Create the gallery again
gallery-recreate-intro = A new, empty gallery takes the place of the one that was not found. The captures that were in it cannot be recovered. Choose its name, folder and password.
gallery-missing-capture = The capture was not stored, because the gallery “{ $name }” was not found. Open the gallery to connect it again or to create it anew?

## Browsing

gallery-subtitle = { $count ->
    [0] No captures yet
    [one] One capture
   *[other] { $count } captures
}
# The time a capture was taken; $hour and $minute have two digits.
gallery-time = { $hour }:{ $minute }
gallery-empty = No captures yet. Copied and saved captures will appear here.
# Heading of one day of captures.
gallery-day = { $month ->
    [1] January
    [2] February
    [3] March
    [4] April
    [5] May
    [6] June
    [7] July
    [8] August
    [9] September
    [10] October
    [11] November
   *[12] December
} { $day }, { $year }
gallery-problems-heading = Captures that cannot be shown
gallery-badge-new = New
gallery-badge-tampered = Changed on disk
gallery-badge-unreadable = Unreadable
gallery-back = Back
gallery-zoom-hint = Click the picture to see it at its real size, and drag it with the right button.
gallery-copy = Copy
gallery-export = Export PNG…
gallery-delete = Delete…
gallery-copied = The capture was copied.
gallery-exported = The capture was exported.
gallery-error-action = Lockshot could not do this with the capture.
gallery-error-tampered = This capture was changed on disk after it was saved, so it is not shown.


## Main window (Slint)

gallery-window-title-named = { $name } – Lockshot Gallery
# The time a capture was taken; $hour, $minute and $second have two digits.
gallery-time-seconds = { $hour }:{ $minute }:{ $second }
# A capture's size in pixels.
gallery-size = { $width } × { $height }
# A thumbnail's title; captures are numbered from the oldest, which is 1.
gallery-capture-title = Capture { $number }
# Under a thumbnail's title: $time as gallery-time-seconds writes it, $size as gallery-size.
gallery-capture-details = { $time } · { $size }
gallery-day-count = { $count ->
    [one] one capture
   *[other] { $count } captures
}
gallery-toolbar-export = Export…
gallery-open = Open
gallery-reedit = Re-edit
gallery-theme = Theme
gallery-properties = Properties
gallery-shortcut-open = Enter
gallery-shortcut-copy = Ctrl+C
gallery-shortcut-export = Ctrl+S
gallery-shortcut-reedit = Ctrl+E
gallery-shortcut-properties = Alt+Enter
gallery-shortcut-delete = Del
gallery-status-selected = { $count ->
    [0] None selected
    [one] One selected
   *[other] { $count } selected
}
# When the capture was taken; every number but $year has two digits.
gallery-status-created = Created { $month }/{ $day }/{ $year } { $hour }:{ $minute }:{ $second }
# $unlocked and $locks are times of day, as gallery-time-seconds writes them.
gallery-status-unlocked = Unlocked { $unlocked } · locks at { $locks }
gallery-status-thumbnails = Thumbnails
gallery-status-percent = { $percent }%


## Actions (Slint)

gallery-delete-title-count = { $count ->
    [one] Delete this capture?
   *[other] Delete these { $count } captures?
}
gallery-delete-text-count = { $count ->
    [one] It is deleted for good and cannot be brought back. Backups and older copies of the gallery folder are not reached by this.
   *[other] They are deleted for good and cannot be brought back. Backups and older copies of the gallery folder are not reached by this.
}
gallery-exported-count = { $count ->
    [one] The capture was exported.
   *[other] { $count } captures were exported.
}
gallery-deleted-count = { $count ->
    [one] The capture was deleted.
   *[other] { $count } captures were deleted.
}
gallery-export-folder-title = Choose a Folder for the Exported Captures
gallery-close = Close
gallery-theme-system = Follow Windows
gallery-theme-light = Light
gallery-theme-dark = Dark
gallery-property-created = Created
gallery-property-changed = Changed
gallery-property-versions = Versions
gallery-property-size = Size
gallery-property-screen = Screen kept
gallery-property-monitors = Monitors
gallery-property-annotations = Annotations
# Every number but $year has two digits.
gallery-property-date-time = { $month }/{ $day }/{ $year } { $hour }:{ $minute }:{ $second }
gallery-property-never = Never
gallery-property-pixels = { $width } × { $height } pixels
gallery-property-screen-selection = Only the selected region
gallery-property-monitors-value = { $count ->
    [one] One monitor
   *[other] { $count } monitors
}
gallery-property-annotations-value = { $count ->
    [0] None
    [one] One annotation
   *[other] { $count } annotations
}
gallery-property-unknown = Could not be read


## Viewer (Slint)

gallery-viewer-title = { $capture } – { $gallery }
gallery-previous = Previous
gallery-next = Next
gallery-fit = Fit
# The zoom button that shows the capture at its real size.
gallery-actual-size = 100%
# Where the capture in a viewer is among those of the gallery.
gallery-viewer-position = { $position } of { $total }
gallery-viewer-annotations = { $count ->
    [0] No annotations
    [one] 1 annotation
   *[other] { $count } annotations
}
gallery-viewer-hint = Wheel: zoom · left button: drag · ← →: browse

## What unlocking found

gallery-notice-new = { $count ->
    [one] One capture was saved while the gallery was locked. Anyone who can write to its folder could have added it.
   *[other] { $count } captures were saved while the gallery was locked. Anyone who can write to its folder could have added them.
}
gallery-notice-arrived = { $count ->
    [one] One capture was added while the gallery was open. Anyone who can write to its folder could have added it.
   *[other] { $count } captures were added while the gallery was open. Anyone who can write to its folder could have added them.
}
gallery-notice-tampered = { $count ->
    [one] One capture was changed on disk after it was saved and is not shown.
   *[other] { $count } captures were changed on disk after they were saved and are not shown.
}
gallery-notice-missing = { $count ->
    [one] One capture was removed from the gallery outside Lockshot.
   *[other] { $count } captures were removed from the gallery outside Lockshot.
}
gallery-notice-untrusted = { $count ->
    [one] One key of the gallery was changed on disk, so the captures sealed to it cannot be read.
   *[other] { $count } keys of the gallery were changed on disk, so the captures sealed to them cannot be read.
}
gallery-notice-header = Warning: the gallery's algorithm or public key was changed on disk. Captures taken since then may have been readable by whoever changed it.

## Deleting

gallery-delete-title = Delete this capture?
gallery-delete-text = It is deleted for good and cannot be brought back. Backups and older copies of the gallery folder are not reached by this.
gallery-delete-confirm = Delete
gallery-cancel = Cancel

# Re-editing a capture.
gallery-reedit-failed = Lockshot could not open the capture for re-editing.
gallery-reedit-damaged = The annotations of this capture cannot be read, so it is not opened for re-editing.
gallery-property-versions-value = { $count ->
    [0] None
    [one] One earlier version
   *[other] { $count } earlier versions
}
gallery-versions = Versions…
gallery-versions-title = Versions of capture { $number }
gallery-versions-none = This capture has no earlier versions. Saving a re-edit over it keeps the scene it replaces here.
gallery-version-title = Version { $number }
# $time as gallery-property-date-time writes it, $size as gallery-size.
gallery-version-taken = Taken { $time } · { $size }
gallery-version-saved = Saved { $time } · { $size }
gallery-restore = Restore
gallery-version-restored = Version { $number } is back. The scene it replaced was kept as a version.

## Several galleries

gallery-galleries = Galleries
gallery-galleries-other = Other Galleries
gallery-galleries-new = New Gallery…
gallery-galleries-add = Add Existing Gallery…
gallery-galleries-remove = Remove from List…
gallery-settings = Settings
gallery-open-existing = Open an Existing Gallery…
gallery-add-dialog-title = Choose the Folder of a Gallery
gallery-add-not-gallery = This folder does not hold a Lockshot gallery. Choose the folder the gallery was created in.
# $name: the gallery's name. $path: its folder.
gallery-remove-question = Remove “{ $name }” from the list? Its files stay in { $path }, and Add Existing Gallery brings it back.

## Re-editing a capture from a larger screen

gallery-larger-title = This Capture Comes From a Larger Screen
# $width × $height: the stored screen. $monitor-width × $monitor-height: the monitor it opens on.
gallery-larger-text = It was taken on a screen of { $width } × { $height } pixels, larger than this monitor ({ $monitor-width } × { $monitor-height }). At real size, it opens around the selection, with the screen's edges out of view. Cropped, it opens the part around the selection that fits the monitor, and saving it makes a new capture.
gallery-larger-real = Open at Real Size
gallery-larger-crop = Open Cropped
