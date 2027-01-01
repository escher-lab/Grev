{notes}

## Installing it

Download **{file}** below and open it. It is for 64-bit Windows 11, and needs no administrator.
Windows 10 should do as well, but has not been tried.

**Windows warns you about it,** because it does not know Grev: the installer carries no certificate
that Windows would accept. Where it says _Windows protected your PC_, press **More info** and then
**Run anyway**. Your browser may ask before that whether to keep the file.

**Some Windows 11 computers refuse it outright,** with no button to go on. They have Smart App
Control switched on, which lets no unknown program without a certificate through. It can only be
switched off for the whole computer, and that is not worth doing for Grev.

## Checking the file first

Open PowerShell in the folder that the file is in, and type:

```powershell
Get-FileHash .\{file}
```

It must answer with this, in capital letters or not:

```text
{checksum}
```

GitHub also vouches that the file was built [from the code of this version]({proof}). With GitHub's
own program, `gh`, that can be checked too:

```powershell
gh attestation verify .\{file} --repo escher-lab/Grev
```

## Updating, and removing it

If you say yes, Grev looks once a day for a new version, and shows you what changed before it fetches
anything. To install one by hand, open its installer: your books and settings stay as they are.
Windows' Settings remove Grev again, under **Apps**. That never touches a book.

## If you use a screen reader

All of Grev can be worked by keyboard, and a machine checks every page for names, labels and contrast.
That finds only part of what can be wrong. If you use Grev with a screen reader, please
[say what you meet](https://github.com/escher-lab/Grev/issues/new/choose): what is not read out, what is
read out badly, and where you get stuck.

## The source

_Source code_ below is the source of this version. `Cargo.lock` and `pnpm-lock.yaml` in it name every
crate and package that went into it, which are at crates.io and npmjs.com. Grev is free software, under
the GNU General Public License, version 3 or later.
