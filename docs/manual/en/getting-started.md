# Getting started

## Install

Lockshot has no installer. Download the `.zip` from the
[releases page](https://github.com/ClaudeDuty/lockshot/releases) and extract its `Lockshot` folder to
a place of your own, such as `C:\Tools`. Do not put it inside `Program Files`, because Lockshot writes
its settings next to itself. These are the programs:

| File | What it is |
| --- | --- |
| `lockshot.exe` | The program that captures. It stays in the notification area, by the clock |
| `lockshot-gallery.exe` | The gallery and the Preferences. `lockshot.exe` opens it for you |
| `lockshot-cli.exe` | Optional: the [command line](cli.md) |

Start `lockshot.exe`. No window opens: a camera icon appears in the notification area. If you do not
see it, look under the arrow that shows hidden icons.

The executables are not digitally signed, so Windows may show "Windows protected your PC" the first
time. Make sure the files came from the project's own page before choosing **More info** and **Run
anyway**. To check the download, compare what this command shows with the SHA-256 on the releases
page:

```powershell
Get-FileHash .\lockshot-0.1.0-windows-x64.zip
```

To start Lockshot with Windows, turn it on in the [Preferences](preferences.md), on the **General**
page.

## Your first capture

1. Press **Print Screen**. The screen freezes and darkens.
2. Drag with the left button to choose a region.
3. Draw on it if you want, with the bar beside the region.
4. Press **Ctrl+C** to copy it, or **Ctrl+S** to save it as a PNG file.

Esc leaves without keeping anything. If Print Screen does nothing, see
[Troubleshooting](troubleshooting.md#print-screen-does-not-capture).

## Your first gallery

Captures are only kept once there is a gallery. To create one:

1. Double-click the camera icon, or right-click it and choose **Gallery**.
2. Give the gallery a **Name** and choose a **Place**. The gallery gets a folder of its own there,
   and the window shows its full path.
3. Type a **Password** twice.
4. Leave **Public-key algorithm** as it is unless you have a reason to change it. The recommended
   one is meant to resist quantum computers.
5. Choose **Create Gallery**.

> **There is no way to recover a lost password.** Without it nobody can read the gallery, not even
> you. Keep it in a password manager, or [add a second password](gallery-settings.md#passwords) and
> keep that one somewhere safe.

From now on, every capture you copy or save is also kept in the gallery. Capturing never asks for
the password: only looking at the gallery does.

Already have a gallery, on a USB drive for instance? Choose **Open an Existing Gallery…** on the
same screen and pick its folder.

## The icon's menu

Right-click the camera icon:

| Item | What it does |
| --- | --- |
| **Capture** | Captures now, the same as the shortcut |
| **Gallery** | Opens the gallery, the same as a double click |
| **Save Captures To** | Chooses which gallery receives new captures |
| **Preferences** | Opens the [Preferences](preferences.md) |
| **Exit** | Closes Lockshot |

## Updating

1. Close the gallery, and choose **Exit** in the icon's menu.
2. Extract the new version over the old folder, replacing the files. Your settings, in
   `lockshot.toml`, are not in the `.zip` and stay as they are.
3. Start `lockshot.exe`.

A new version may update the format of a gallery when it opens it, and older versions no longer open
it after that. Make a [backup](security.md#backing-up) first.

## Removing Lockshot

Turn off **Start Lockshot with Windows** in the Preferences, choose **Exit** in the icon's menu and
delete the program's folder. Your galleries are in the folders you chose and stay there: delete them
too only if you do not want the captures any more.
