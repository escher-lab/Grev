# Security

## Reporting a problem

Please do not describe a security problem in a public issue. Report it privately instead,
[with this form](https://github.com/escher-lab/Grev/security/advisories/new). Only the people who
look after Grev can read it there. The form can also be reached from
[Grev's page on GitHub](https://github.com/escher-lab/Grev): open **Security and quality**, then
**Report a vulnerability**.

Say which version you have, what somebody could do, and how to see it happen. Use made-up data.
**Never send a real book, bank statement, receipt or price key,** not even privately.

## Which versions are looked after

The newest release only. There is none yet, so for now that means the code on `main`.

## What matters most

Grev opens files that strangers made: PDFs, photos, e-invoices, bank statements and GnuCash books.
The most serious problem would be a file that makes Grev run a program, read or change other files,
or send anything anywhere. The key for fetching prices matters too: it must never leave the
system's keychain except to go to the service it belongs to.

## What is known already

- Documents are read in a helper process of their own, which is locked in: on Windows it runs in an
  AppContainer that has been granted nothing, and in a job with limits of its own. A document that
  took the helper over could open none of your files, reach no network, start no other program, and
  use neither your other windows nor the clipboard. It could still see what is on the screen, and
  perhaps which keys are pressed, though it has nowhere to send that. It could read what Windows
  lets every program in such a container read: Windows' own files, the programs installed for
  everyone and some of your settings. It could write in a folder that Windows keeps for the helper
  alone, and put up a window of its own. And it could have Grev show something false for itself, or
  for the documents read right after it.
- The lock is only as strong as Windows. It is Windows' firewall service that keeps the helper off
  the network, so where somebody has turned that service off, the helper may be able to reach it.
- Where the lock cannot be made, no document is read. Grev has a lock only for Windows so far, so on
  other systems documents are only kept.
- Only the reading of documents is locked in. "Open original" hands a document to the program that
  Windows opens such files with. Bank statements, price lists, tax rates and GnuCash books are read
  by the app itself.
- Neither a book nor a copy of it is encrypted, nor is what is taken out of it. Anyone who can open
  its folder, the second place that was chosen for its copies, or the folder that everything was
  taken out to, can read it.
- Installers are not signed, so Windows warns about them.
