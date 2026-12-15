# Preferences

Right-click the camera icon and choose **Preferences**. Every change is saved at once, and no
password is needed.

## General

| Setting | What it does |
| --- | --- |
| **Language** | English or Portuguese, or the language of Windows. The gallery changes the next time it opens |
| **Start Lockshot with Windows** | Starts it when you sign in. If you move the program's folder, start it once from the new place |
| **Scrolling down makes annotations bigger** | Turn it off to reverse the mouse wheel |

## Capture

| Setting | What it does |
| --- | --- |
| **Capture shortcut** | Click the field and press the new keys. **Use Print Screen** goes back to the default |
| **Keep copied captures in the gallery** | When off, Copy only copies |
| **Keep captures saved to a file in the gallery** | When off, Save only writes the file |
| **Keep the whole frozen screen with each capture** | Lets you choose a new region when re-editing. When off, only the region is stored, which takes less space |
| **Keep copies out of clipboard history and the cloud clipboard** | When off, copies may appear in Win+V |
| **File name** | The name suggested when saving and exporting. See below |

Even with the two settings about keeping captures off, **Save to Gallery** still keeps one when you
ask for it.

In a file name, `{date}` becomes the date, `{time}` the time and `{number}` the capture's number in
the gallery. `Report {number} {date}` gives `Report 12 2026-12-14.png`.

## Gallery

| Setting | What it does |
| --- | --- |
| **Gallery shortcut** | Opens the gallery from anywhere. Off until you choose one |
| **Lock the gallery after** | From 1 to 60 minutes without use |

A shortcut needs Ctrl, Alt or Win, except with the keys F1 to F24, Print Screen, Pause, Scroll Lock
and Insert.

## The settings file

Everything above, and the list of your galleries, is in `lockshot.toml`, next to the program. To move
Lockshot to another computer, copy its folder with that file in it. If a gallery ends up in another
place, add it with **Add Existing Gallery…**.

The file has no password and nothing about your captures, but it does show where your galleries are.
You can delete it, with Lockshot closed, to go back to the defaults. Your galleries are not touched,
and you add them to the list again.
