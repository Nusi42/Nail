# Printing and saving as PDF

Nail prints a message, a whole conversation, an event or an agenda of your
calendars, and saves any of them as a PDF file.

## Printing

Press **Ctrl+P** on a selected message, use **Print the message…** in the
reader's toolbar, **Print the conversation…** in a message's right-click
menu, **Print the event…** / **Print an agenda…** in the calendar's
toolbar, or the command palette. The print dialog shows what will be
printed and lets you choose:

| Option | What it does |
| --- | --- |
| Paper size | A4, A5, Letter or Legal |
| Orientation | Portrait or landscape |
| Headers | Basic (from, to, cc, date, subject) or all (also reply-to and the Message-ID) |
| Include quoted text | Off replaces quoted parts of plain-text replies (lines starting with `>`) with a short note |
| List attachments | Names and sizes of the attachments at the end |
| Load remote images | Only where the reader loads remote content for this message anyway (you allowed the message, its sender or its domain) |
| Print background colours | Off saves ink |

**Print** opens a print preview with Nail's printing style and then the
Windows print dialog. When the print dialog closes, you are back where you
were. **Print** and **Close** at the top of the preview are not printed.

The printout always uses light colours, also when Nail is dark. A theme can
style printouts with its `print.*` parts and `print=` colours (see the
[theme reference](theme-reference.md)).

Messages are printed as the reader shows them, in the order of the
conversation for a conversation, each message on a new page. HTML mail keeps
its layout, colours and inline pictures; remote images are printed only when
**Load remote images** is ticked and the reader would load them. Nail fetches
them before printing, so the printout needs nothing from the internet. Images
that are not printed (blocked, unreachable or more than 25 MiB of pictures in
one message) leave no empty frame on the page; they are counted in a note
below the message. Links in the printout
are text, not something to click. Plain-text mail prints as text.

## Agendas

**Print an agenda…** prints your events between two days (at most one
year):

- **List** — only the days with events, one after another;
- **Day** — every day on its own page, also free days;
- **Week** — a page per week;
- **Month** — a month grid per page.

Tick the calendars to print; with none ticked, the calendars shown in your
calendar are printed.

## Saving as PDF

The print window's buttons are **Print**, **Save as PDF…** and **Cancel**.
In the desktop app on Windows, **Save as PDF…** asks where to save the file
(type the path or choose **Browse…**); **Save PDF** then writes the PDF
directly, with the paper size and options you chose. Nail says where the
file went and how big it is, and **Done** closes the window.

On macOS and Linux, and in a browser (Nail's web mode and the remote UI),
Nail cannot write the PDF itself, so **Save as PDF…** asks for no file and
says what to do instead: use **Print** and choose **Save as PDF** (or
**Microsoft Print to PDF**) as the printer in the print dialog.
