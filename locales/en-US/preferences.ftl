## The Preferences window

prefs-window-title = Lockshot Preferences
prefs-page-general = General
prefs-page-capture = Capture
prefs-page-gallery = Gallery
prefs-language = Language
prefs-language-note = The gallery shows a new language the next time it opens.
prefs-language-system = Follow Windows
# Each language by its own name, the same in every language.
prefs-language-en-US = English
prefs-language-pt-BR = Português (Brasil)
prefs-autostart = Start Lockshot with Windows
prefs-wheel = Scrolling down makes annotations bigger
prefs-capture-shortcut = Capture shortcut
prefs-gallery-shortcut = Gallery shortcut
prefs-shortcut-hint = Click the field and press the new shortcut. Esc leaves it as it was.
prefs-shortcut-recording = Press the shortcut…
prefs-shortcut-print-screen = Use Print Screen
prefs-shortcut-off = Turn Off
prefs-shortcut-none = None
prefs-shortcut-needs-modifier = Hold Ctrl, Alt or Win with this key, so it does not take typing away from other programs.
prefs-shortcut-invalid = This key cannot be used in a shortcut.
prefs-shortcut-same = The capture and the gallery cannot use the same shortcut.
prefs-store-on-copy = Keep copied captures in the gallery
prefs-store-on-save = Keep captures saved to a file in the gallery
prefs-full-screen = Keep the whole frozen screen with each capture
prefs-full-screen-note = It lets you re-edit a capture with a new selection. When off, only the selected region is kept.
prefs-private-clipboard = Keep copies out of clipboard history and the cloud clipboard
prefs-file-name = File name
prefs-file-name-note = Suggested when saving and exporting. { "{date}" } is the date, { "{time}" } the time and { "{number}" } the capture's number in the gallery.
# $name: the file name the pattern gives a capture taken now.
prefs-file-name-example = Example: { $name }
prefs-lock = Lock the gallery after
prefs-lock-note = Without use. The gallery also locks when it is closed and when the computer goes to sleep.
prefs-lock-minutes = { $minutes ->
    [one] 1 minute
   *[other] { $minutes } minutes
}
prefs-close = Close
prefs-error-save = Lockshot could not save the preferences.
prefs-error-autostart = Lockshot could not change whether it starts with Windows.
