# Albums Plan (Plan item 77 phase 2: SFTP)

Albums like Lightroom Classic's collections, owner request 2026-11-26.
Everything but SFTP is done; the full plan as it stood (Lightroom
reference, code check, items 75, 76, 77 phase 1 and 78 with 70, their
decisions and validation) is in `HANDOFF-ARCHIVE.md`, "Superseded
ALBUMS_PLAN.md, 2026-12-09". Plan entry: `UPSTREAM_FEATURE_GAP.md`
item 77.

## Progress

- Item 75 New Album, drag and drop, target album: `1.144.0`–`1.144.1`,
  `169b1ddf`.
- Item 76 Export Album, export Destination, Original format:
  `1.150.0`–`1.150.6`, `83067404`, `ec265f97`.
- Item 77 phase 1, Publish albums to a folder: `1.151.0`–`1.151.2`,
  `d7b38ad2`; Export switch in an open album `1.151.3`, `dfa3f714`.
- Item 78 with 70, smart albums and Library filter presets:
  `1.152.0`–`1.152.3`, `dd8cec79`, `336e9213`, `0fb5178c`.
- **Item 77 phase 2, SFTP: started 2026-12-09** (owner: "let's do the
  sftp too", on `dev/slider-previews-albums`, ahead of wave 9). Steps:
  1 backend (`russh`, `russh-sftp`, per-OS keyring stores; `sftp.rs`:
  servers, host keys, sign-in, upload; publish over SFTP), tested in
  `cargo test` against an in-process `russh` SFTP server (a real sshd
  cannot start inside the agent sandbox); 2 the setup UI (Folder or
  SFTP server, server dialog, password and host key prompts); build
  `1.153.0`; the owner tests against a real server.
  - Step 1 done (2026-12-09): `sftp.rs`, `album_publish.rs` over SFTP;
    4 end-to-end tests against an in-process server (host key unknown,
    changed, revoked with zero sign-in attempts; password; encrypted key
    file; `.part` upload, replace, delete tidy-up).
  - Step 2 done (2026-12-09): "Set Up Publishing…" shows Folder… / SFTP
    Server… in the section (the "asks" of the decision, no extra
    modal); `SftpDestinationModal`, `SftpSecretModal`, `useSftpAccess`;
    upload progress on the main button. A typed secret with Remember
    unticked deletes a remembered one (decision: "removed when the box
    is unticked").
  - Built in `1.153.0`; **owner check pending** against a real server
    (macOS). Linux Secret Service, Windows Credential Manager and the
    Windows agent pipe are compiled only on macOS so far.
  - `1.153.1` (2026-12-09): owner found ssh-agent sign-in failing while
    Terminal `ssh` worked (Terminal reads `~/.ssh` key files; the agent
    held none) and the dialog then asked for a password. Owner decision
    (2026-12-09, "simple without compromising security"): one
    **SSH Key** method that does what `ssh` does, agent keys then
    `id_ed25519`, `id_ecdsa`, `id_rsa`; a key offered by the agent is
    not offered again from its file; locked keys ask the passphrase
    once the others were refused; failures say why, never a password
    prompt. Replaces the ssh-agent method (`agent` reads as `sshKeys`);
    Key File stays. End-to-end test added.
  - `1.153.2` (2026-12-09, owner "yes" to the three follow-ups): the
    SFTP start waits for the server's answer, so "not allowed for this
    account" (refused, or accepted and closed at once; the owner's
    second user) is told apart from a login script breaking SFTP and
    from no answer; Forget Host Key in the server editor (app's own
    known_hosts only; the user's file is never edited, the toast names
    `ssh-keygen -R`); the panel refreshes when the dialog closes.
    Tests: shell-only user end to end, `without_host` unit test.
  - `1.153.3` (2026-12-09, owner: an edit did not always show as
    changed, Publish still sent the right photo): the summary followed
    only `album.images` and Publish; `keyword_index.rs` now sends
    `edits-saved` (photo paths) for every batch of sidecar writes and
    `useAlbumPublishing` re-plans when one is in the album. Applies to
    folder albums too.
  - Open: the plain `rename` fallback (servers without
    `posix-rename@openssh.com`) is not covered by the test server.

## Kept from the finished items

- **Deferred to the GUI work (owner 2026-12-08/09):** right-click
  Publish entries, the album-list publish icon and counts, the Publish
  layout, and the Library filter preset menu ("a bit hidden" inside the
  Quick Filter row). GUI work done 2026-12-10 (item 106, merged
  `f2beb1d9`): the filter preset menu moved to the Library header
  (`1.159.0`), the counts landed with 5c (`1.164.0`); the other points
  are decided below and wait to be built.
- **Export panel content must be consistent (owner 2026-12-09, for the
  GUI work or sooner):** which panel shows (the album's export/Publish
  or the selection export) is still ambiguous. Example: in a published
  (SFTP) album, double-click a photo, edit it, click the back arrow:
  back in the album, the panel no longer shows the album's publishing
  setup. Cause: opening a photo closes the Library export panel
  (`useAppNavigation.ts`, `isLibraryExportPanelVisible: false`), the
  edited photo stays selected, and the rule "a selection exports the
  selection" (`getAlbumToExport` in `utils/albums.ts`) then wins when
  the panel is reopened. Options shown to the owner: a published album
  always shows its Publish whatever is selected (LrC-like, selection
  export through right-click); or keep the rule and restore the panel
  as it was after the editor. Owner 2026-12-09: **leave it for the GUI
  work**; "there are multiple layers to the export now which makes
  things a bit complex" (selection export, album export, smart album
  export, Publish to folder or SFTP), so the GUI work should design
  them together, not patch this one path. **Decided (owner
  2026-12-10, after the GUI work): a switch at the top of the Export
  panel inside an album, "Album | Selection (N)".** The panel opens on
  the album (its Publish or album export); the switch exports only the
  selected photos instead; nothing changes silently.
- **Right-click Publish entries (decided, owner 2026-12-10): all four.**
  A plain album's right-click menu gets, each only where it applies and
  greyed while a Publish runs: Publish N Photos (published album; same
  progress as the panel button; greyed "Published" when nothing waits),
  Set Up Publishing… (album not yet published; opens the Export panel on
  the album with the Folder / SFTP choice), Republish All and Stop
  Publishing… (published album; the panel's confirmation).
- **Album-list publish icon (decided, owner 2026-12-10): icon plus
  waiting count.** A published album's icon becomes a publish icon
  (folder-arrow for a folder destination, cloud-arrow for SFTP); when
  photos wait, a small accent count (e.g. "↑3") beside the name. Code
  check first: the waiting count must stay cheap for every published
  album in the list, not only the open one.
- **Publish sections in the grid (owner 2026-12-11, built `1.166.0`,
  Plan item 131):** a published album lists New Photos to Publish,
  Modified Photos to Re-Publish, Photos with Missing Originals and
  Published Photos, as LrC does. The open album's Publish state is now
  read whenever it opens (before: only once its Export panel opened),
  which also gives the album-list count above one source to build on.
- **The panel shows the album's own settings (owner 2026-12-11, built
  `1.166.1`, Plan item 132):** found when an SFTP album published full
  size after quality and size were changed in the panel. Changes save
  to the album; Use Current Settings is gone.
- **Next: wave 10a `dev/album-publish` (owner 2026-12-11):** the four
  points below (Plan item 123, moved from wave 13) plus a Publish bar
  above a published album's grid (Plan item 133), so opening the album
  shows its publishing without opening Export. Steps: 1 switch and
  panel layout (`1.167.0`, owner-checked 2026-12-11); 2 Publish bar,
  Publish moved out of the panel (`utils/albumPublish.ts`,
  `PublishDialogs`) so the bar and right-click can run it (built
  `1.168.0`, owner-checked 2026-12-11); 3 right-click entries, plus
  Mark as Up-to-Date for photos in the Modified section only (owner
  2026-12-11: records the current fingerprint, writes no file; built
  `1.169.0`, owner-checked 2026-12-11); fix `1.169.1` (owner-checked
  2026-12-11): missing originals
  (owner 2026-12-11: "I do not see which one is missing"; the album
  list drops photos whose file is gone, so the grid's Missing
  Originals section of `1.166.0` could never fill): the status
  line's "N originals missing" opens a list of their paths with
  Remove from Album (owner chose this over grid placeholders); the
  empty section is dropped; 4 cost check (done 2026-12-11: a live
  count for every album reads every photo's edit file, next to the
  originals, at startup and after changes; owner chose a **remembered
  count**: each album's record keeps its waiting photos, refreshed
  after a Publish, whenever the album is open, and per edited photo;
  changes made outside the app show once the album is opened); album
  list destination icon and accent count (built `1.170.0`,
  owner-checked 2026-12-11: record
  field `waiting`, `list_published_albums`; also counts photos added
  to the album and feeds the right-click Publish N Photos of a closed
  album).
- **Publish layout (decided, owner 2026-12-10): Publish block on top.**
  Under the Album | Selection switch, one Publish section: destination
  (icon, server or folder, Change…), status line ("3 waiting · 45
  published") and a … menu with Republish All and Stop Publishing…;
  then the export settings as today; Publish N Photos stays the bottom
  button. Section dividers as in the other panels. Owner 2026-12-11:
  a published album's panel has no Destination section (only the
  Publish block's destination); Destination shows for a one-off album
  export and for Selection. The Publish bar above the grid (item 133)
  comes in addition to this block.
- **Known limits (stated to the owner):** "Reading library…" has no
  "N left"; smart albums export but are not published (Publish needs an
  album's stored photos); a build that edits a smart album drops rule
  rows only a newer build knows.
- **Not yet checked by the owner (item 78 validation):** a smart album
  from a filter shows the same photos as the filter; the first index read
  on a large external-disk library (time, no extra spin-ups); an older
  build still shows every plain album.

## Owner decisions that apply to SFTP (2026-11-26)

- 7. **Remembered settings:** an album with a publish destination
  remembers its export preset and destination (like an LrC published
  collection).
- 8. **Upload:** SFTP only. No plain FTP (it sends the password
  unencrypted), no FTPS, WebDAV, S3 or photo-site APIs for now. Immich
  stays Not wanted (owner 2026-11-10).
- 9. **Sign-in:** SSH keys through ssh-agent, or a password typed once
  per app session and kept in memory only. Passwords are never stored.

## Item 77: Publish albums (phase 1 done, phase 2 SFTP)

**Owner 2026-12-07:** item 77 follows LrC Publish Services: the app
tracks what is at an album's destination and in which state, so Publish
writes only what differs.

- **P1 Destinations:** phase 1 a local or mounted folder (done); phase 2
  SFTP on the same tracking. Phase 1 keeps the destination behind one
  small interface (exists, write, delete; no listing) so SFTP adds a
  second destination without touching the tracking.
- **P2 What needs writing (owner 2026-12-08):** the app's own record only
  (a fingerprint of the photo's edit, the album's export preset and the
  original file); the destination is **not** listed or checked. Publish
  writes new and changed photos; **Republish All** writes every photo
  again. A new file's name is still checked before writing, so a file
  the app did not publish is never silently overwritten. P3 deletes from
  the record; an already missing file is skipped.
- **P3 Removed photos:** the next Publish lists the files it would delete
  and asks once; only files the app itself published are ever deleted.
- **Confirmed in phase 1 (owner 2026-12-08):** Publish is manual, never
  automatic; virtual copies are published (rendered, `_VC01` names); the
  record is local app data under `albums/publish/` (in the settings
  backup); names follow the album's File Naming and a renamed published
  file is replaced; Publish always renders (the Original format stays a
  one-off export).

**Phase 2: SFTP** (original design, 2026-11-26):

**Owner 2026-12-09: "security is paramount".** Every choice below takes
the safer option even when it costs speed or convenience; anything
security-relevant that is not decided here is asked, not assumed.

- An album can publish to an **SFTP destination**: host, port, user,
  remote folder, sign-in method (SSH key through ssh-agent, or password).
  The export preset and naming come from phase 1's publish setup.
- Publish renders the changed photos with the album's settings into a
  temporary folder, uploads them, then deletes the temporary folder (also
  after a failure or cancel). Progress and cancel like export.
- **Security (owner priority; speed is secondary):**
  - Library: `russh` + `russh-sftp` (pure Rust, same code on macOS, Linux
    and Windows). Do not use `ssh2` (C libssh2 and OpenSSL on Linux).
    Check the crates' current versions, licences and maintenance before
    adding.
  - Host keys checked against `~/.ssh/known_hosts`. Unknown host: show
    the key's SHA-256 fingerprint and ask before trusting; a changed key
    is an error that names the host, never a prompt to accept. Trusted
    keys added by the app go to the app's own known-hosts file, not the
    user's.
  - Sign-in: ssh-agent (`SSH_AUTH_SOCK`) first. A password, if chosen, is
    asked once per app session, kept in memory only, and dropped on quit.
    Nothing secret is written to settings, logs, toasts or error
    messages. No keychain (decision 9), so no Linux Secret Service
    dependency.
  - Each file is written as `name.part` and renamed when complete, so a
    broken upload never leaves a half file under the real name. Remote
    paths are built from the album's remote folder and the export file
    name only; reject `..` and absolute names.
  - Destinations live in settings or the publish record (no secrets in
    them). Older builds ignore the field.
- **Windows:** ssh-agent on Windows is a named pipe (OpenSSH agent) or
  Pageant; it must compile and fail clearly if it can't connect. macOS
  and Linux are the tested platforms.

## Open points (ask one at a time when phase 2 starts)

- One destination per album, or reusable servers picked per album?
  (Proposal: reusable servers, the album picks one plus a remote folder.)
  Phase 1 answer (owner 2026-12-08): each album stores its own
  destination folder; servers decided when phase 2 starts.
  **Answered (owner 2026-12-09): reusable servers** (name, host, port,
  user, sign-in method), set up once; a published album picks a server
  plus a remote folder.
- Where servers are managed? **Answered (owner 2026-12-09): in the
  publish setup.** Set Up Publishing… asks Folder or SFTP server; SFTP
  opens a dialog to pick a saved server or add, edit or remove one, then
  the remote folder. No Settings page now (a place can come with the GUI
  work).
- Key file sign-in as well? **Answered (owner 2026-12-09, after the
  difference was explained): yes, all three methods:** ssh-agent; key
  file (only its path saved; a passphrase asked once per app session,
  memory only); password (once per app session, memory only). Extends
  decision 9.
- How are passwords and key passphrases kept? **Answered (owner
  2026-12-09; revises decision 9's "never stored, no keychain"): OS
  credential store, opt-in.** Asked at Publish with a "Remember" tick
  box, off by default; ticked, the secret goes to the macOS Keychain,
  Windows Credential Manager or Linux Secret Service (`keyring` crate),
  removed when the server is removed or the box is unticked. Without an
  OS store (a Linux session with no keyring) it is asked every time.
  Never in app files, settings, logs or backups. Unticked, the secret is
  used for that Publish only and wiped from memory (zeroized). Told to
  the owner: ad-hoc signed builds make macOS ask for Keychain access
  again after each update; a stored secret is readable by anything
  acting as the user (macOS asks first). Keys need no prompt when they
  have no passphrase or are in ssh-agent.
- Which algorithms? **Answered (owner 2026-12-09): modern only:**
  Curve25519 / ML-KEM key exchange, Ed25519, ECDSA and RSA-SHA2 keys,
  ChaCha20-Poly1305, AES-GCM, AES-CTR. No SHA-1, DSA, 3DES or CBC; an
  old server that offers nothing else gets a clear error.

## Validation (beyond `AGENTS.md`)

- A test SFTP server (OpenSSH in a local container or VM): key sign-in
  through the agent, password sign-in, unknown host prompt, changed host
  key refused, cancel mid-upload (no `.part` left under the real name,
  temp folder removed), no secret in logs.
