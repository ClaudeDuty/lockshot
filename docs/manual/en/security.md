# Security and backups

## In short

- Your captures are stored encrypted, and only your password opens them.
- Capturing does not need the password. Anyone can drop a capture into the gallery, but only the
  password takes one out.
- **If you lose every password, the captures are lost.** There is no recovery and no back door.

## What can be seen without the password

Someone with access to the gallery's folder can see the gallery's name, the labels of its passwords,
how many captures there are, their approximate sizes and when the files were written. The pictures,
the annotations and the details of each capture cannot be read.

## What Lockshot does not protect

- **Files you save or export.** They are ordinary PNGs.
- **What you copy.** It is in the clipboard until something else replaces it, and any program can read
  the clipboard.
- **An open gallery.** While it is unlocked, a malicious program running under your account could read
  what you can. Close the gallery when you are done.
- **Older copies of the folder.** They keep opening with the passwords they had.
- **Hidden parts, inside the gallery.** See
  [What redaction does and does not protect](text-and-redaction.md#what-redaction-does-and-does-not-protect).

Lockshot has not been audited by an independent third party.

## Choosing a password

Length matters most. Several random words, or a long password from a password manager, is a good
choice. Lockshot makes each attempt slow, but that does not save a short or common password.

## Backing up

A gallery is one folder, with a file called `gallery.lockshot` and a folder called `blobs`. Both are
needed.

1. Close the gallery, and do not capture anything during the copy.
2. Copy the **whole folder** to another drive or to a cloud service. It stays encrypted there.
3. To use the copy, choose **Add Existing Gallery…** in the gallery and pick its folder.

Do this from time to time: there is no automatic backup. Keep the password somewhere other than the
backup.

Avoid keeping the gallery you use every day in a folder that a service synchronizes between computers.
It may copy half of a change, or mix files from both sides. Copying a closed gallery to it is fine.

## If someone learned your password

1. [Change the master key](gallery-settings.md#master-key). Changing only the password is not enough.
2. Make a new backup, and delete the old ones.
3. Assume that person can read whatever was in any copy of the folder they may have made.

## The algorithms

By default a gallery uses ML-KEM-1024, HKDF-SHA-384 and AES-256-GCM, a combination meant to resist
future quantum computers, and Argon2id for the password. The other choices, offered when you create a
gallery and in its settings, are for those who have a specific need. Those not prepared for quantum
computers show a warning.

The format of the files is described in [FORMAT.md](../../FORMAT.md).
