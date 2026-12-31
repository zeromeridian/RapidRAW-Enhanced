# Libraries: How They Work

A library is a way of organising photos: which folders you see, and your
albums and stacks. You can have several libraries, for example one for
client work and one for family photos. One is open at a time.

If you need only one library, you have nothing to do. ThisIsRAW starts with
one called **My Library**.

## What belongs to a library

| Each library has its own | The same in every library |
| --- | --- |
| Folders, pinned folders and folder icons | Edits, masks and virtual copies |
| Albums and smart albums | Ratings, flags and colour labels |
| Stacks | Keywords, AI tags and photo information |
| What an album has published | Presets, profiles and LUTs |
| Sorting, filter and last view | Theme, shortcuts and all other settings |
| Last import choices | SFTP servers |

**If you know Lightroom Classic:** a library is like a catalog, with one big
difference. A Lightroom catalog holds its own edits, so a photo can look
different in two catalogs. In ThisIsRAW the edits are saved beside the
photo. A photo that is in two libraries looks the same in both. For two
versions of a photo, make a virtual copy.

Your photos stay in their own folders. A library only points to them, so
making one doesn't copy or move any photo.

## Making a library

1. Choose **File → New Library…**
2. Give it a name.
3. Keep the suggested place (a ThisIsRAW folder in your Pictures folder) or
   choose another one.
4. Choose **Create and Open**.

ThisIsRAW restarts and shows the new library. It is empty: add your folders
as you did the first time.

The library is a folder with the name you gave it. A drive connected to your
computer is the safest place. On a network drive the library can be damaged,
so ThisIsRAW warns you there.

## Opening another library

- **File → Open Recent Library** lists the ones you used last.
- **File → Open Library…** opens one from its folder.
- **Settings → Library** lists them all.

ThisIsRAW restarts each time. Before that it saves everything still waiting
to be saved, so you can switch right after an edit. If you have unsaved
changes in LUT Studio, it asks first.

Some work can't be interrupted: an import, an export or Publish, a preset on
many photos, AI Denoise or Super Resolution in the background, a search for
duplicates, a keyword change, or a photo merge. ThisIsRAW then tells you what
is running and stays where it is. Wait until it is done, or cancel it.
Lighter background work, such as making thumbnails or AI tagging, just stops
and is done later.

Once you have two libraries, the top bar shows the name of the open one.

### Choosing at launch

ThisIsRAW opens the library you used last. To choose each time, turn on
**Settings → Library → Ask which library to open at launch**. Press Return
for the library you used last. You are not asked when you open a photo from
another app.

## Managing your libraries

In **Settings → Library** you can, for each library:

- **Open** it.
- **Rename** it. Its folder on disk keeps the old name.
- **Show in File Explorer**, which shows its folder (in the Finder on a Mac).
- **Remove from List.** The library's files stay where they are, and Open
  Library brings it back. The open library and your first one can't be
  removed.

**To move a library,** open a different one, move the folder, then choose
Open Library… and pick it in its new place. Your first library can't be
moved this way, because it lives in the app's own data folder. You can copy
it instead; see "Copying your first library to a folder" below.

**To delete a library for good,** remove it from the list, then delete its
folder yourself. Your photos and their edits aren't in it, so they stay. Its
albums and stacks are gone.

## The same photos in two libraries

You can add the same folder to two libraries. ThisIsRAW tells you when you
do. In detail:

- **Edits, ratings and keywords** are the same in both. After you switch,
  ThisIsRAW reads the shared folders again in the background, so smart
  albums and the Keyword List can need a moment.
- **Renaming, moving and deleting** a photo or folder in one library is
  followed by the others when you open them: in their folders, albums,
  stacks and publish records. Their drive need not be connected at the time.
- **Stacks:** with XMP Metadata Sync on, stacks are also saved beside the
  photos, so the two libraries share them. If you stack the same photos
  differently, the library you opened last wins.

**What is not followed:**

- Changes made in the Finder or another app.
- Changes made while a library was removed from the list.
- Renames, moves and deletions made before version 2.57.0.

In these cases the photo is missing from the other library's albums. Add it
to them again.

### Example

*Weddings* and *Best Of* both contain the folder `2026 Miller Wedding`. In
*Best Of*, the photo `DSC_0412.RAF` is in the album *Portfolio*.

1. You open *Weddings*, give the photo five stars and rename it to
   `Miller-018.RAF`.
2. Later you open *Best Of*. The photo is still in *Portfolio*, under its
   new name and with five stars.

## Backups

**File → Back Up Settings…** saves your settings, presets, LUTs, profiles
and SFTP servers, and **the library that is open**. Your photos are not in
it. To back up every library, open each one and back it up.

When you restore a backup:

| The open library | What happens |
| --- | --- |
| is the one the backup was made from | It is replaced by the backup. |
| is empty | The backup goes into it. |
| is another one | ThisIsRAW asks for a name and place, and makes a new library. The open one stays as it is. |

In every case your settings, presets, LUTs and profiles are replaced too.
SFTP servers that aren't in the backup stay. ThisIsRAW first saves what you
have now and keeps the last three of these safety copies in the folder
`restore-backups` in its data folder.

### Copying your first library to a folder

1. Open My Library and choose **File → Back Up Settings…** Leave **Include
   library catalog** on in Settings → Storage.
2. Choose **File → New Library…** and pick the place you want.
3. In the new, empty library, choose **File → Restore Settings…** and pick
   the backup.

You now have two libraries with the same folders and albums. The first one
stays in the list. New albums and stacks go only into the one you work in.

## If something goes wrong

**"Your library could not be opened"** at launch usually means that its drive
is not connected. Nothing was changed. Connect the drive and choose **Try
Again**, or open another library. ThisIsRAW never puts an empty library in
its place. If the library is damaged, **Restore from Backup…** makes a new
library from your last backup.

**A library shows "Not available"** in Settings: connect its drive. If you
moved its folder, use Open Library… to show ThisIsRAW where it is now.

**An SFTP server can't be removed** while an album in any of your libraries
publishes to it, or while a library can't be reached to check. The message
names the library.
