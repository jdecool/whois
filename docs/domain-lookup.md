# Domain lookup

The form accepts domain names and HTTP(S) URLs.
The application uses the Public Suffix List to reduce inputs like `https://www.example.co.uk/page` to `example.co.uk`.
The service caches the IANA RDAP directory in memory for 24 hours after loading it.
When the directory has no HTTPS RDAP service for an extension, the service falls back to a built-in list of registry RDAP services missing from the directory, currently `.ch` and `.li`.
It fetches RDAP records on demand.

After validation, the form redirects to a shareable URL for the RDAP record, such as `/lookup/example.co.uk`.

The [API](api.md) and the form share the IANA directory cache.
