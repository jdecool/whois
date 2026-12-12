WHOIS RDAP
==========

Look up public domain registration information (RDAP) from a web form or a JSON API, shipped as a single binary that keeps recent lookups and registration history in a SQLite file.

## Quickstart

```sh
make run
```

The app is then served at **http://127.0.0.1:8000**.
Prerequisites, distributable macOS and Linux binaries and server deployment are in [Getting started](docs/getting-started.md).

## Documentation

- [Documentation index](docs/README.md) - how the app is built, run and deployed, its API contract, and the architecture decision records behind it.
- [GLOSSARY.md](GLOSSARY.md) - the glossary: terms whose meaning is not obvious from the code.

## Screenshot

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshot-dark.png">
  <img alt="RDAP record for example.com in the WHOIS RDAP web interface" src="docs/screenshot-light.png">
</picture>
