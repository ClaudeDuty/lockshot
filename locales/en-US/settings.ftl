## The gallery's Settings: name, passwords and keys

# $name: the gallery's name.
settings-window-title = { $name } – Gallery Settings
settings-page-general = General
settings-page-passwords = Passwords
settings-page-security = Security
settings-close = Close

settings-name = Name
settings-rename = Rename
settings-renamed = The gallery was renamed.
settings-details = Details
settings-folder = Folder
settings-created = Created
# A moment written out; $time is like 23:04:05.
settings-moment = { $month ->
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
} { $day }, { $year } at { $time }
settings-captures = Captures
settings-size = Size on disk
# $whole and $fraction: a size with one decimal place.
settings-size-value = { $unit ->
    [kb] { $whole } KB
    [mb] { $whole }.{ $fraction } MB
   *[gb] { $whole }.{ $fraction } GB
}
settings-passwords-count = Passwords
settings-algorithms = Algorithms
settings-unknown = Unknown

settings-passwords-intro = Each password opens the whole gallery, and a gallery has up to 8. The labels are stored in the clear, so they should not hint at the passwords. Copies of the gallery folder made before a change still open with the passwords they had.
settings-first-password = Main Password
# $number: the password's place in the list.
settings-password-unnamed = Password { $number }
settings-password-change = Change…
settings-password-remove = Remove…
settings-password-add = Add Password…
settings-form-add = Add a password
# $label: the password's label.
settings-form-change = Change “{ $label }”
settings-form-remove = Remove “{ $label }”
settings-label = Label
settings-new-password = New password
settings-repeat-password = Repeat the new password
settings-current-password = One of the gallery's passwords
settings-change-note = Leave the new password empty to change only the label.
settings-form-save = Save
settings-form-remove-confirm = Remove
settings-working = Working…
settings-password-added = The password was added.
settings-password-changed = The password was changed.
settings-password-renamed = The label was changed.
settings-password-removed = The password was removed.
settings-master-progress = { $total ->
    [one] Changing the master key: { $done } of 1 capture.
   *[other] Changing the master key: { $done } of { $total } captures.
}
settings-page-master = Master Key
settings-master-intro = Changing the master key makes a new master key and key pair and signs the gallery again. An old password, or an old copy of the gallery's folder, opens nothing saved from now on. Every current password is removed, and the gallery then opens only with the new passwords you set here.
settings-master-current = One of the current passwords
settings-master-new = New passwords
settings-master-add = Add Another Password
settings-master-remove = Remove
settings-master-change = Change the Master Key
settings-master-changed = { $count ->
    [one] The master key was changed. The gallery now opens only with the new password.
   *[other] The master key was changed. The gallery now opens only with the { $count } new passwords.
}
settings-master-pin-failed = The master key was changed, and the gallery now opens only with the new passwords, but Lockshot could not record the new key in lockshot.toml. Captures are not stored until the gallery is opened again.
settings-error-master-empty = Type each new password, or remove the one left empty.
settings-error-master-repeated = Two of the new passwords are the same. Each must be different.
settings-error-same-password = Each new password must differ from every password this gallery already has.
settings-master-damaged-versions = { $count ->
    [one] One capture has a damaged old version, so the master key cannot change. Open the versions of the re-edited captures to find it, and delete the capture first.
   *[other] { $count } captures have a damaged old version, so the master key cannot change. Open the versions of the re-edited captures to find them, and delete the captures first.
}
settings-error-last = A gallery keeps at least one password.
settings-error-too-many = A gallery has at most 8 passwords.
settings-error-label = A label needs 1 to 50 characters.
settings-error-failed = Lockshot could not change the passwords. Nothing was changed.

settings-security-intro = Changing keys moves every capture to a new key pair, without encrypting the images again. With the same algorithms, it only makes a new key pair. It protects what is captured from now on: copies of the gallery folder made before stay as they were, and it does not help if a password leaked.
settings-security-current = In use
settings-security-algorithm = New public-key algorithm
settings-security-password = One of the gallery's passwords
settings-security-change = Change Keys
# $done of $total: captures whose keys moved so far.
settings-security-progress = { $total ->
    [one] Changing keys: { $done } of 1 capture.
   *[other] Changing keys: { $done } of { $total } captures.
}
# $algorithms: the new ones, by name.
settings-security-done = The keys were changed. New captures use { $algorithms }.
settings-security-not-clean = This gallery has alerts to look at first (a capture or a key changed or removed on disk). Look at them in the gallery, then change its keys.
settings-security-unreadable = { $count ->
    [one] One capture cannot be read, so the keys cannot change. Delete it first.
   *[other] { $count } captures cannot be read, so the keys cannot change. Delete them first.
}
settings-security-failed = Lockshot could not change the keys. Nothing was changed.
settings-security-pin-failed = The keys were changed, but Lockshot could not record the new key in lockshot.toml. Captures are not stored until the gallery is opened again.
