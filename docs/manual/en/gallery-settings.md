# Gallery settings

With the gallery open, choose **Settings** in the toolbar. These settings belong to the open gallery.
Those of the whole program are in the [Preferences](preferences.md).

## General

Rename the gallery, and see its folder, when it was created, how many captures it has, how much disk
it uses and its algorithms. The gallery's name can be seen without the password. Renaming the gallery
does not rename its folder.

## Passwords

A gallery has from 1 to 8 passwords, and each one opens all of it. A second password is a good safety
net, in case you forget the first.

- **Add Password…**, **Change…** and **Remove…** ask for one of the current passwords.
- To change only a label, choose **Change…** and leave the new password empty.
- The last password cannot be removed.

Labels can be read without any password, so do not put hints in them.

> **Changing a password does not shut out someone who already knew it.** A copy of the gallery's
> folder made before the change still opens with the old password, and holds the keys that also open
> later captures. If a password leaked, change the [master key](#master-key).

## Security

**Change Keys** gives the gallery a new pair of keys, with the same algorithm or with another one. Its
main use is moving to a different algorithm. It asks for a password and shows its progress. The
passwords stay the same.

You do not need to do this regularly, and it does not help if a password leaked.

## Master key

This is what to use **if someone learned one of your passwords**.

1. Type one of the current passwords.
2. Fill in the new password. **Add Another Password** adds more, up to 8. They must differ from each
   other and from every current one.
3. Choose **Change the Master Key**.

Every current password is removed, and the gallery opens only with the new ones. An old password, or
an old copy of the folder, opens nothing saved from then on.

It cannot take back what someone already copied: a copy of the folder made earlier still opens with
the password it had, and shows what was in it.

Make a new [backup](security.md#backing-up) afterwards.
