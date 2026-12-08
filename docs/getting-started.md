# Getting started

## Prerequisites

- Rust 1.99 or later.
- Docker, only to build the Linux binary from a Mac.
- HTTPS access to the IANA directory and registry RDAP services, needed for lookups.

## Run locally

```sh
make run
```

This command builds the application for the current machine and starts the server on <http://127.0.0.1:8000>.
The HTML templates and CSS are embedded at compile time with `laravel::embed!`, so the binary needs no other files.

## Build distributable binaries

The Makefile targets an Apple Silicon Mac as the build machine.

| Command | Binary |
| --- | --- |
| `make compile-macos` | `dist/whois-rdap-macos-arm64` |
| `make compile-linux` | `dist/whois-rdap-linux-x86_64` |
| `make compile-all` | Both binaries |

```sh
./dist/whois-rdap-macos-arm64
```

You can move and run the binary on its own.

## Deploy on a Linux server

The Makefile builds for Linux x86-64 using the Debian 12 GNU toolchain.
The target server requires glibc 2.36 or later.

```sh
APP_URL=https://whois.example.org WHOIS_LISTEN=127.0.0.1:8000 ./whois-rdap-linux-x86_64
```

| Variable | Default | Purpose |
| --- | --- | --- |
| `WHOIS_LISTEN` | `127.0.0.1:8000` | Address and port the server listens on. |
| `APP_URL` | `http://` + the listen address | Public URL of the site. Laravel uses it to validate the host. |

Configure the reverse proxy to preserve the public site's `Host` header and forward traffic to the listen address.
The `/up` endpoint checks that the application has started.
