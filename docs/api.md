# RDAP API v1 contract

While the server is running, the interactive Stoplight Elements documentation is available at [`/api/docs`](http://127.0.0.1:8000/api/docs).
The server exposes the [OpenAPI specification](openapi.yaml) at `/api/openapi.yaml`.
The browser loads the Stoplight JavaScript and CSS from jsDelivr.

`GET /api/v1/rdap?domain=example.com` looks up an RDAP record.
The required `domain` parameter accepts a domain name or an HTTP(S) URL.
The API resolves the input to the registrable domain, just as the form does.
The API is available without a key on the same host as the form and supports server-to-server calls and same-origin browser requests.
A successful call feeds the domain's [registration history](domain-lookup.md#registration-history) but never the recent lookups.

A successful `200 OK` response returns the RDAP record directly as `application/json`.
The example below shows a record for `example.com`.

```json
{
  "domain": "example.com",
  "unicodeName": null,
  "registrar": "Example Registrar",
  "events": [{ "action": "registration", "date": "2020-01-01T00:00:00Z" }],
  "statuses": ["active"],
  "nameservers": ["ns1.example.net"],
  "source": "rdap.example.net",
  "rdap": {
    "objectClassName": "domain",
    "ldhName": "example.com",
    "handle": "EXAMPLE-001",
    "entities": [{
      "objectClassName": "entity",
      "roles": ["registrar"],
      "vcardArray": ["vcard", [["fn", {}, "text", "Example Registrar"]]]
    }],
    "events": [{ "eventAction": "registration", "eventDate": "2020-01-01T00:00:00Z" }],
    "status": ["active"],
    "nameservers": [{ "objectClassName": "nameserver", "ldhName": "ns1.example.net" }],
    "secureDNS": { "delegationSigned": false }
  }
}
```

`domain` is the ASCII form of the registrable domain that was looked up.
`source` is the hostname of the RDAP service.
`unicodeName` and `registrar` are `null` when the record omits that information.
Lists are empty when no data is available.
Event actions and dates use the values supplied by the registry.

`rdap` contains the complete document supplied by the registry, which is also available in the web interface.
Fields vary by registry and may include entities and their contact details, name server IP addresses, DNSSEC data, notices, and RDAP extensions.

Lookup errors also use the `application/json` content type.
The response contains an `error` object with a stable `code` and an English `message`.
Automated clients can rely on `code`.

| Status | Code | Condition |
| --- | --- | --- |
| `400` | `invalid_domain` | The parameter is missing, empty, longer than 2,048 characters, repeated, or invalid. |
| `422` | `unsupported_extension` | Neither the IANA directory nor the built-in list of unlisted services has an HTTPS RDAP service for this extension. |
| `404` | `not_found` | The RDAP service found no record for this domain. Registration availability is unknown. |
| `502` | `rdap_unavailable` | The RDAP lookup failed. |

The API and form share the IANA directory cache.
Lookups run on demand.
The deployment's reverse proxy handles rate limiting.

