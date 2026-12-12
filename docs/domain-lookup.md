# Domain lookup

The form accepts domain names and HTTP(S) URLs.
The application uses the Public Suffix List to reduce inputs like `https://www.example.co.uk/page` to `example.co.uk`.
The service keeps the IANA RDAP directory for 24 hours after loading it, in the framework's cache, whose default `memory` store lives in the server process.
Lookups that find no directory in the cache wait for a single load, under the cache's lock.
While the cache store fails, such as a Redis or database store that cannot be reached, every lookup is unavailable.
When the directory has no HTTPS RDAP service for an extension, the service falls back to a built-in list of registry RDAP services missing from the directory, currently `.ch` and `.li`.
It fetches RDAP records on demand.

After validation, the form redirects to a shareable URL for the RDAP record, such as `/lookup/example.co.uk`.
The form is sent by `POST` with a CSRF token.
When the input names no registrable domain, the form sends the user to the home page with the error and the input, rather than back to a result page that would show its own record under the error.
`GET /lookup?domain=example.co.uk` still redirects to the same URL, for browser search shortcuts and existing links, and shows the error on the form when the input is invalid.
When the CSRF token has expired and the input names a registrable domain, the form still redirects to its record, as a lookup that is neither public nor private.

The [API](api.md) and the form share the IANA directory cache.

## Recent lookups

The home page lists up to 10 registrable domains, newest first, each with the time of its latest public lookup in UTC, to the second.
Lookups are ordered to the microsecond, so two lookups in the same second keep their order.
A domain appears once, however many times it was looked up.
Only a public lookup counts: a form submission whose "Private lookup" box is unchecked, which is the default.
Opening a result link, refreshing a result page, calling the API, a private submission and a failed lookup never change the list.
The application stores no information about who made a lookup.

## Private lookups

Ticking "Private lookup" keeps the submission out of the recent lookups.
The box stays ticked on the result page that the submission opens, and on the form when the input is invalid.
Refreshing that page or opening its link shows the box unticked again.
A result page reads only a submission of its own domain, so a public submission from another tab of the same browser never makes a private lookup public.

## Registration history

Every successful lookup, from the form, a result link or the API, feeds the registration history of its domain, including private lookups.
A new registration snapshot is stored only when the domain handle, registrar, statuses, name servers or events differ from the domain's latest snapshot.
The comparison ignores the order of statuses and name servers, the case of name servers, and the date of the last RDAP database update, which registries refresh on every answer.
Each snapshot keeps the full RDAP document and its capture time.
The history is kept without limit and is not displayed yet.

The data is stored in a SQLite file.
A storage failure is logged and never blocks a lookup: the record is still shown, and the home page then shows no recent lookups.
