# Recorded responses

Answers EODHD and the European Central Bank might give, written by hand from each service's
documentation. Every figure is made up, and every security is invented. Tests, and
`books serve --fetch-fixtures`, answer from these, so neither ever reaches the real services.

`index.json` lists each address answered: its path (one ending in `*` answers every address that
begins with what comes before it), any parts of its query that must match, the status, and the
file to answer with, or to answer with zipped. An address not listed is answered 404.

- A key of `refused-key` is refused (401).
- `LIMIT.US` finds the day's calls used (402), `PLAN.LSE` is not in the plan (403), and
  `FAST.US` is asked for too fast (429, wait 2 seconds). Any symbol not listed is unknown (404).
- `BRLO.LSE` is quoted in pence.
