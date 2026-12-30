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

The newest release only. Until the first one is out, that means the code on `main`.

## What matters most

Grev opens files that strangers made: PDFs, photos, e-invoices, bank statements and GnuCash books.
The most serious problem would be a file that makes Grev run a program, read or change other files,
or send anything anywhere. An update that installs something else than what this project released
would be as serious. The key for fetching prices matters too: it must never leave the system's
keychain except to go to the service it belongs to.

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
- Installers carry no certificate, so Windows warns about them. Each release's page gives the
  checksum of its installer, and GitHub's proof of the code that it was built from.
- Grev looks for new versions only once somebody has said yes to that. GitHub then sees the
  computer's internet address, and that it is Grev that asks.
- An update is checked against this project's own key before it runs, and an older version cannot be
  passed off as a newer one. The key is among the secrets of this repository. GitHub gives it to one
  step of a release alone, and only after one of the people who look after Grev has said yes to that
  release. Whoever had both the key and the right to publish here could give every Grev that updates
  itself a program of their own.
- Grev's pages are shown by WebView2, a part of Windows. If that crashes, the report on it stays on
  the computer, as it could hold pieces of a book. Microsoft does collect
  [other data on how WebView2 runs](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/data-privacy),
  which no app can switch off. If Grev itself crashes, Windows does what its own settings say, as
  with every program.
