# Troubleshooting

## Print Screen does not capture

Lockshot warns you when it starts if it cannot use the key. The usual reasons:

- **Windows opens the Snipping Tool instead.** In the Windows **Settings → Accessibility → Keyboard**,
  turn off **Use the Print screen key to open screen capture**, then restart Lockshot.
- **Another program took the key**, such as another screenshot tool. Close it or turn its shortcut
  off, then restart Lockshot.
- **Lockshot is not running.** Look for the camera icon by the clock, also under the arrow that shows
  hidden icons.

You can also choose another shortcut in the [Preferences](preferences.md). Meanwhile, use **Capture**
in the icon's menu.

## Captures do not appear in the gallery

- There is no gallery yet. Copy and Save then work without keeping anything. Double-click the camera
  icon to create one.
- They are going to another gallery. See **Save Captures To** in the icon's menu.
- Keeping copied or saved captures was turned off in the [Preferences](preferences.md), on the
  **Capture** page.
- You left with Esc or Close, which keeps nothing.

## "The capture was not stored: the gallery's key was changed on disk"

The gallery's public key is not the one Lockshot saw when you last opened it. Open the gallery. If it
shows a warning about the algorithm or the public key, read [Warnings](gallery.md#warnings). If it
opens without one, for example because you put back a backup made before a change of keys, new captures
are kept again from then on.

## The gallery's folder was not found

Its drive is disconnected, or the folder was moved, renamed or deleted.

- Connect the drive and choose **Try Again**.
- If you moved the folder, choose **Other Galleries**, then **Add Existing Gallery…**, and pick its
  new place.
- **Create It Again** makes a new, **empty** gallery. It does not bring the captures back.

## I forgot the password

There is no way to recover it. If the gallery has other passwords, any of them opens it. Otherwise
nobody can read the captures. You can create another gallery and keep capturing.

## The gallery takes a second or so to open

That is on purpose: it is what makes guessing the password slow.

## "The gallery could not be opened"

- An older Lockshot cannot open a gallery already opened by a newer one. Use the newer version.
- Its files may be damaged. Restore the folder from a [backup](security.md#backing-up).

## The keys or the master key cannot be changed

If the settings say that the gallery has alerts, or that a capture cannot be read, look at the captures
the gallery marks. Delete the damaged ones, or restore a backup, and try again. Nothing is changed
while the problem remains.

## The preferences went back to the defaults

`lockshot.toml` could not be read, or Lockshot cannot write in its own folder. Move it out of
`Program Files` to a folder of your own.

## Reporting a problem

Open an issue on the project's GitHub page, with your version of Windows, how many monitors you use and
the steps that lead to the problem. **Do not attach a gallery, a password or a capture with personal
data.**
