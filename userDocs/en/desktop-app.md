# The Nail desktop app on Windows

This page covers what only the Windows desktop app does: updates and
*About Nail*, the tray and starting with Windows, default apps, mail that
other programs hand to Nail ("Send to → Mail recipient"), and the welcome
screen on the first start. In a browser (remote access, `nail serve`)
these settings are not available.

## The welcome screen

The first time you start Nail it shows a welcome screen with three
things to set up. You can change all of them later in Settings.

- **Open e-mail links with Nail.** Windows lets only you choose which app
  opens e-mail links, calendar links and mail files. *Choose in Default
  apps* opens the right page in Windows Settings. The screen also shows
  what e-mail links open now.
- **Start with Windows.** Nail then starts when you sign in, in the
  notification area without a window, so new mail, rules and reminders
  work from the start.
- **Bring your mail along.** *Import…* opens the import assistant: mail,
  contacts and calendars from Thunderbird, mbox or Maildir files and
  calendar and contact files (see [Importing and exporting](import-export.md)).

*Get started* closes the screen for good; closing it with × (or Esc) skips
it the same way. To see it again, use the *Welcome screen* command.

## Updates and About Nail

*About Nail* shows the version and the build it was made from (the
commit and its date), the channel (a release, a pre-release or a
development build), how Nail was installed (with `Nail-setup.exe`, by your
organization, as a portable copy or as a development build), for whom
(just you or all users of the PC), the architecture, the operating system,
the WebView2 version, the install and data folders, whether Nail is the
mail program for "Send to → Mail recipient" (the same as in Settings →
Default apps; only on Windows, in the desktop app), and the licence.
In the desktop app, the install and data folders have an **Open** button
that shows the folder in Explorer (only Nail's own folders, nothing else);
if a folder cannot be opened, About says so below the facts.
Below that is the update status, then links to what's new in this version,
the source code and the licence, and **Third-party licences**: in a release
it opens a searchable list of every open-source package Nail is built with
(Rust crates and the UI's npm packages, with their versions and licences);
a build without that list (such as a development build) links the
version's release page instead, where the software bill of materials is
published. **Copy details** puts all of it on the clipboard as plain text,
for a bug report.

Open it with **F1**, from the account button at the bottom of the rail
(*About Nail*), from the rail's right-click menu, from the command palette,
or in **Settings → General → About Nail**. In the browser (web mode) it
shows what the server knows and marks the facts only the desktop app has.

In **Settings → Desktop app** you choose:

- **Check for updates automatically.** At start and once a day.
- **Download updates in the background.** Otherwise Nail tells you about
  a new version and waits for *Download*.

What the update status can show:

| Status | What you can do |
| --- | --- |
| Up to date / checks automatically | *Check now* |
| Checking for updates… | Wait a moment |
| Version x is available | Read *What's new*, then *Download* |
| Downloading version x… | The bar shows the progress |
| Version x is ready | *Restart to install*: Nail closes, installs and starts again. If you quit Nail instead, the update is installed then and Nail does not start again by itself |
| A problem (no connection, invalid signature, …) | *Try again*. An update with an invalid signature is never installed |
| Updates are off | Nothing — see below |

Updates are signed, and Nail checks the signature before it installs
anything. Your mail and settings stay as they are.

**When updates are off.** Nail says why instead of offering the buttons:

- *Your organization installs updates for Nail.* — Nail was installed
  from the MSI package. Your IT department updates it.
- *Updates are turned off by your organization's policy.*
- *The portable copy is updated by hand* — download the new version and
  replace the folder.
- *Development builds do not update themselves.*

Nail is offered the newest release. Pre-releases (beta versions) are never
offered as updates; to try one, download it from its release page and
install it by hand.

## Tray and startup

Nail shows an icon in the notification area while it runs. A left click on
it opens the window; its menu has **Open Nail**, **New message** (opens an
empty message), **Check mail** (synchronizes every account now) and **Quit
Nail**. Starting Nail again (from the Start menu, a link or a file) brings
a hidden window back.

In **Settings → Desktop app**:

- **Keep Nail running in the notification area** when you close the
  window. Mail sync, rules, reminders and connected AI apps keep working.
  Choose *Quit* in the tray icon's menu to end Nail.
- **Start Nail with Windows.** Nail starts when you sign in to Windows.
  When your administrator installed Nail to start for everyone on the PC
  (the MSI's `AUTOSTART=1`), the switch is on, locked, and says so: only
  an administrator can turn it off.
- **Start in the notification area, without a window.** Only when Nail
  starts with Windows; open it from the tray icon.
- **Allow "nail plugin dev" to load plug-ins into this app.** For people
  who write plug-ins: `nail plugin dev` can then load a plug-in from a
  folder into the running app. Only programs on this PC that can read
  your Nail data folder can connect. While it is on, the address it
  listens on is shown. Leave it off otherwise.

## Default apps

**Settings → Desktop app** lists what Nail can open — e-mail links
(`mailto:`), calendar links (`webcal:`, `webcals:`), e-mail files
(`.eml`), calendar files (`.ics`), contact files (`.vcf`) — and whether
Nail is the mail program other programs use for "Send to → Mail
recipient". For each one it shows *Nail is the default*, *Another app is
the default* or *Windows does not tell* (Windows does not reveal this for
every kind).

Windows never lets an app make itself the default. *Choose in Default
apps* opens Windows Settings on Nail's page; choose Nail there and come
back. Nail reads the state again when you return; *Check again* does it
by hand.

If Nail says it is not listed in Windows Settings, or that the component
for "Send to → Mail recipient" is not installed, run the installer again
to repair or add it.

## Mail from other programs ("Send to → Mail recipient")

When Nail is the system's mail program, "Send to → Mail recipient" in
File Explorer, "Send as attachment" in Office and the "e-mail this"
commands of other programs open Nail's composer with the recipients,
subject, text and files the program passed. A note above the message
names the program, for example *WINWORD.EXE prepared this message. Check
it, then press Send.*

If Nail is not running, the program starts it — except a program that
runs as administrator: it never starts Nail (Nail would then run as
administrator too), so start Nail normally first. A Nail you started as
administrator takes messages only from programs that run as
administrator.

**Nail never sends for another program.** Some programs ask the mail
program to send without showing a window. Nail opens the composer
anyway, and the message goes only when you press *Send*. Programs that
expect a silent send see the composer instead. The message is saved as a
draft, so closing the composer keeps it in *Drafts*.

Nail gets its own copies of the files when the program hands them over,
so the program may delete its files right away. Each file must fit the
composer's attachment limit (25 MB); a larger file is refused and the
program reports that the attachment is too large. If Nail has no e-mail
account yet, the program is told to set one up first. If Nail is not
running, it is started.

## Pop-out windows

A message, Settings, filter rules, the outbox or snoozed messages can leave
Nail's main window and become a window of its own on your desktop — **Open in new window** in its title bar — for
example a message on a second monitor. It has its own taskbar entry, Nail
remembers where it was (also across monitors), and **Return to main
window** puts it back. See [Windows](windows.md#pop-out-windows-desktop-app).

## File dialogs, printing and PDF files

Wherever Nail needs a file or folder — importing, exporting, backups, the
recovery kit, a PDF — **Browse…** opens the usual Windows dialog. In a
browser (the local web mode) you type the full path instead.

Nail never writes over an existing file unless you agreed to it: when you
pick an existing file in the Save dialog, Windows asks whether to replace
it, and only then Nail replaces it (in one step — the old file stays
complete until the new one is written). A typed path that already exists
is refused; choose another name or pick the file with **Browse…**.
Exports also have **Replace existing files**.

**Print** (Ctrl+P on a message) uses the Windows print dialog. **Save as
PDF** writes the message, conversation, event or agenda straight to a PDF
file with the page size and orientation you chose, without a printer
dialog (see [Printing](printing.md)).

## Layout options

The three settings pages are widgets you can place anywhere in your
`layout.kdl` ([Layout reference](layout-reference.md)). Each takes one
option:

| Widget | Option | Default | Meaning |
| --- | --- | --- | --- |
| `update-settings` | `show-installation` | `#true` | The version and installer line above the update status |
| `desktop-settings` | `show-dev-endpoint` | `#true` | The "nail plugin dev" switch |
| `default-apps` | `show-mapi` | `#true` | The "Send to → Mail recipient" row |
| `about-nail` | — | | What **About Nail** shows (Settings → General → About Nail) |

For example `default-apps show-mapi=#false`. The actions `system.about`,
`system.whats-new`, `system.check-updates`, `system.first-run` and
`system.default-apps` can be bound to keys or put on toolbars;
`system.about` is on **F1**.
