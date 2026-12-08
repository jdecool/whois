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
