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

- Documents are read in a helper process of their own, but that helper is not locked in yet. It has
  the same rights as the app. Locking it in is planned before the first release.
- Neither a book nor a copy of it is encrypted, nor is what is taken out of it. Anyone who can open
  its folder, the second place that was chosen for its copies, or the folder that everything was
  taken out to, can read it.
- Installers are not signed, so Windows warns about them.
