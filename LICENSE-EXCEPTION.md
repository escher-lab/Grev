# A permission added to the licence

Grev is under the GNU General Public License, version 3 or (at your option) any later version. Its
text is in [LICENSE](LICENSE). This page adds one permission to it, as section 7 of the licence
allows.

## Why it is needed

Grev sets its PDFs with [Typst](https://typst.app). Typst builds two sets of data into every program
that uses it, and neither can be left out. Both are free to use, but some of their licences do not
fit together with the GPL:

- the citation styles and locales of the Citation Style Language project, in the `hayagriva` crate,
  under [Creative Commons Attribution-ShareAlike 3.0](https://creativecommons.org/licenses/by-sa/3.0/);
- the hyphenation patterns in the `hypher` crate, each under the licence it states. For some, that is
  the [LaTeX Project Public License](https://www.latex-project.org/lppl/).

## The permission

This is an additional permission under section 7 of the GNU General Public License, version 3.

The copyright holders of Grev give you permission to link or combine Grev, or any work based on it,
with the data named above or with changed versions of that data, and to convey the work that results.

The data stays under its own licences. Everything else in the work stays under the GNU General
Public License.
