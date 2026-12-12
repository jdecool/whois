# RDAP Lookup

The application provides access to public domain registration information.

## Language

**Domain name**

A DNS name whose registration information is being looked up, such as `example.com`.

_Avoid_ · Website, web address.

**Registrable domain**

A **domain name** immediately below a registry's public suffix.
For example, `example.co.uk` is the registrable domain for `www.example.co.uk`.

**RDAP record**

Public registration information for the **registrable domain** being looked up, presented in a format common to all registries.

**Registry RDAP response**

The document returned by the registry's RDAP service in response to a lookup.
It supplies the data for the **RDAP record**.

**IANA RDAP directory**

The directory that maps top-level domains to the registry RDAP services that can answer their registration queries.

**Unlisted RDAP service**

A registry RDAP service that can answer registration queries for a top-level domain but is absent from the **IANA RDAP directory**.
It is consulted only when the directory lists no service for that top-level domain.

**Lookup**

A request for the **RDAP record** of a **registrable domain** at a given moment, made from the web interface or the API.
Only lookups the registry answers count.

_Avoid_ · Whois, search, query.

**Private lookup**

A **lookup** submitted from the lookup form with privacy requested, so it stays out of the **recent lookups**.
Its **RDAP record** still feeds the **registration history**, because registry data is public.

**Public lookup**

A **lookup** submitted from the lookup form without privacy requested.
Only public lookups appear in the **recent lookups**; opening a result link, refreshing it or calling the API is a lookup that is neither public nor private.

**Recent lookups**

The registrable domains most recently looked up through a **public lookup**, each listed once with the time of its latest public lookup.

**Registration snapshot**

One version of a domain's registration data, kept as long as no later **lookup** shows a change.
Registry bookkeeping that changes on every answer, such as the date of the last RDAP database update, is not a change.

_Avoid_ · Revision, version.

**Registration history**

The sequence of a **registrable domain**'s **registration snapshots**, used to trace how the registry's data changed over time.
