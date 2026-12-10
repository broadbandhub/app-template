# app-template

A starting point for an app that runs on a broadband gateway, and a
small working one: `probe` times a DNS lookup and a round trip to one
host, and reports the totals each window.

It exists to show the whole path done properly at the size a gateway
allows: a static binary of under 400 KB, an image that holds nothing
else, a size budget that CI enforces, signed releases, and an install
that has been run on real gateway firmware.

## The space an app gets

A gateway is a networking appliance with a little room left over. Plan
for an app container of about 16 MB of memory and a few megabytes of
disk for everything in it; some gateways give no more. The gateway's
total memory is not the number that matters.

`probe`, measured:

| | |
|---|---|
| Binary, armv7 | 381 KB |
| Binary, aarch64 | 367 KB |
| Binary, x86_64 and the image | 398 KB |
| Resident memory, running on prplOS 5.2.1 | 360 KB |
| Processes and threads | 1 |
| Writes to storage | none |

Three choices get it there, and they are the ones to keep when the code
becomes something else:

- **One static binary in an empty image.** No shell, no libc, no base
  layer. What the image holds is what the gateway stores and loads.
- **No TLS library.** One is about a megabyte. `probe` reports over
  plain HTTP; add TLS when the app needs it and state what it cost.
- **Bounded everything.** One socket per probe, one buffer, totals and
  not samples, nothing kept between windows.

## Run it

```bash
cargo run -- --once          # three samples, one line of JSON, exit
PROBE_HOST=192.0.2.1 PROBE_COLLECTOR_URL=http://collector.example/reports cargo run
```

Settings are environment variables, because that is the one channel
every software module runtime gives an app at install.

| Variable | Sets | Default |
|---|---|---|
| `PROBE_HOST` | Name or IPv4 address to measure | `example.com` |
| `PROBE_PORT` | Port for the TCP round trip | 443 |
| `PROBE_INTERVAL_SECONDS` | Time between samples | 5 |
| `PROBE_WINDOW_SECONDS` | Length of a window | 60 |
| `PROBE_RESOLVER` | Resolver address | first `nameserver` in `/etc/resolv.conf` |
| `PROBE_COLLECTOR_URL` | `http://` URL each window is posted to | none |

Each window is one line on stdout and, with a collector, one POST.
This one came from a prplOS gateway:

```json
{"app":"probe","version":"0.0.0","time":1796933882,"host":"example.com","resolver":"192.168.3.1","dns":{"sent":6,"received":6,"min_us":115,"mean_us":372,"max_us":921},"dns_error":null,"reach":{"sent":6,"received":6,"min_us":12170,"mean_us":189964,"max_us":1077110},"reach_method":"tcp"}
```

Round trips are in microseconds. A probe that got no answer reports
`null`, never zero. `reach_method` is `icmp` where the container may
open a ping socket and `tcp` where it may not, which on most gateways
is the case.

## Install it on a gateway

Through the gateway's software module management: USP `InstallDU()` or
TR-069 `ChangeDUState`, with the image by reference. On prplOS:

```
Device.SoftwareModules.InstallDU(
  URL="docker://<registry>/<owner>/probe:<version>",
  UUID="<a version 5 UUID>",
  ExecutionEnvRef="generic",
  NetworkConfig={AccessInterfaces=[{Reference="Lan"},{Reference="Wan"}]},
  EnvVariable=[{Key="PROBE_HOST",Value="example.com"},
               {Key="PROBE_COLLECTOR_URL",Value="http://<collector>/reports"}])
```

What a gateway gives an app, and what it withholds without saying so,
is in [docs/gateways.md](docs/gateways.md). Read it before the first
install: on the firmware above, four different mistakes all end with
the app reported as running.

[docs/testing.md](docs/testing.md) is the procedure for proving an app
on gateway firmware without owning a gateway.

## Start an app from it

Use this repository as a template, then:

1. Rename the package in `Cargo.toml`, the binary in `Dockerfile` and
   the two workflows, and the app in `app.yaml`.
2. Replace `src/` with the app. Keep the settings in the environment
   and the report honest about what the container could not do.
3. Set the app's own size budget in `app.yaml` and
   `.github/workflows/ci.yml`. Raise it deliberately, with the reason.
4. Run the procedure in `docs/testing.md` and keep what it showed.

`app.yaml` says what the app is, what it ships and what it needs from a
gateway. Each requirement is marked required or optional, with what the
app does without it.

## Releases

Merging the Release PR tags the version and publishes, from the release
workflow: static binaries for armv7, aarch64 and x86_64 with
`SHA256SUMS` and a build provenance attestation each, and an image for
the same three architectures at `ghcr.io/<owner>/<repo>:<version>`,
signed with cosign's keyless signing. `image.txt` on the release gives
the image by digest.

The Release PR is opened by the workflow, so the repository's owner
has to allow that: Settings, Actions, General, "Allow GitHub Actions to
create and approve pull requests", for the organisation and the
repository. Without it the release workflow fails on its first run.

No gateway we know of checks a signature at install. The signatures are
for whoever serves the package to the gateway to check first.

## Limitations

- IPv4 only. A real app must work over both families.
- `http://` collectors only, and no credentials.
- Settings are read at start. Changing one is a reinstall or a restart.
- Run on prplOS 5.2.1 (x86-64, emulated). Nothing here says it runs on
  any other firmware.
