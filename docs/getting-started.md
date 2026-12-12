# Getting started

## Prerequisites

- Rust 1.99 or later.
- Docker, only to build the Linux binary from a Mac.
- HTTPS access to the IANA directory and registry RDAP services, needed for lookups.

## Run locally

```sh
make run
```

This command builds the application for the current machine, applies pending database migrations and starts the server on <http://127.0.0.1:8000>.
On the first run, `key:generate` creates `.env` from `.env.example` with a new `APP_KEY`, so sessions survive restarts.
Edit `.env` to change any of the variables listed below; Git ignores it.
The data is stored in `whois.sqlite` in the working directory, which Git also ignores.
The HTML templates, CSS and database migrations are embedded at compile time, so the binary needs no other files to start.

## Build distributable binaries

The Makefile targets an Apple Silicon Mac as the build machine.

| Command | Binary |
| --- | --- |
| `make compile-macos` | `dist/whois-rdap-macos-arm64` |
| `make compile-linux` | `dist/whois-rdap-linux-x86_64` |
| `make compile-all` | Both binaries |

```sh
./dist/whois-rdap-macos-arm64 key:generate
./dist/whois-rdap-macos-arm64 migrate --force
APP_URL=http://127.0.0.1:8000 ./dist/whois-rdap-macos-arm64
```

You can move the binary on its own.
It is not stateless: it reads `.env` from its working directory, if any, and keeps its data in a SQLite database file, which `migrate --force` creates and brings up to date.

## Deploy on a Linux server

The Makefile builds for Linux x86-64 using the Debian 12 GNU toolchain.
The target server requires glibc 2.36 or later.

```sh
./whois-rdap-linux-x86_64 key:generate --show
export APP_URL=https://whois.example.org APP_KEY=base64:... \
  DATABASE_URL='sqlite:///var/lib/whois-rdap/whois.sqlite?mode=rwc'
./whois-rdap-linux-x86_64 migrate --force
./whois-rdap-linux-x86_64
```

`key:generate --show` prints a new key without writing any file.
Generate the key once and keep it secret; changing it only ends open sessions.
Run without `--show` in the working directory, `key:generate` writes the key to a `.env` file there instead, which the server reads at startup.

The server does not migrate its database when it starts.
Each deploy runs `migrate --force` with the new binary before starting the new version, from one server only, because concurrent runs could apply the same migration twice.
`--force` skips the confirmation that `migrate` asks for when `APP_ENV` is unset or `production`.
`migrate:status` lists the migrations and whether each has run.

| Variable | Default | Purpose |
| --- | --- | --- |
| `APP_KEY` | none | Key that encrypts the session cookie carrying the form's CSRF token and privacy choice. Without it, the server starts and the API works, but every web page fails with a server error and the log asks for a key. |
| `APP_URL` | `http://localhost` | Public URL of the site. In production, the server answers only requests for this host and its subdomains. |
| `SERVER_HOST` | `127.0.0.1` | Address the server listens on. |
| `SERVER_PORT` | `8000` | Port the server listens on. |
| `DB_CONNECTION` | `sqlite` | Name of the database connection. |
| `DATABASE_URL` | `sqlite://whois.sqlite?mode=rwc` | SQLite database URL. A path after `sqlite://` is relative to the working directory, and `sqlite:///` starts an absolute one. `mode=rwc` creates the file if missing. |

The database file and its directory must be writable by the server, because SQLite writes a journal file next to the database.
Back the database file up to keep the registration history, for example with `sqlite3 whois.sqlite ".backup whois-backup.sqlite"`, which is safe while the server runs.
If the database cannot be opened or was never migrated, the server still answers lookups but records nothing, shows no recent lookups and logs the error.

Configure the reverse proxy to preserve the public site's `Host` header and forward traffic to the listen address.
The `/up` endpoint checks that the application has started.
