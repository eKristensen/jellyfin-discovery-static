# jellyfin-discovery-static

A static responder for Jellyfin's client discovery: it answers the clients' discovery query with the servers listed in
its config file, for servers whose own answer doesn't reach the clients, such as one in a container without the host's
network, or on another network. Image: [`docker.io/ekxr/jellyfin-discovery-static:latest`](https://hub.docker.com/r/ekxr/jellyfin-discovery-static)
(arm64).

**Written by an AI.** The code and its documentation were written by Claude, Anthropic's AI model, at its owner's
request, and reviewed by the owner only lightly. It is provided as is, without warranty of any kind: use it at your own
risk (the licences below say the same in full). It is not affiliated with or endorsed by the Jellyfin project.

Jellyfin clients find servers by broadcasting the text `who is JellyfinServer?` over IPv4 to `255.255.255.255`, UDP
port 7359; a server that hears it answers the sender with JSON naming its address, id and name. A broadcast stays on
its network, and a server in a container on a bridge network never hears it. This program, run on the host's network
(or on a router), hears it and answers in the server's place. The clients then connect to the address in the answer,
so that address must be reachable from them.

## What it answers

A datagram containing `who is JellyfinServer?` anywhere, ignoring the case of ASCII letters, from an IPv4 address in one
of its networks, gets one reply per server in the config, each its own datagram, sent from UDP 7359 to the sender's
address and port:

```json
{"Address":"https://media.example.com","Id":"0123456789abcdef0123456789abcdef","Name":"Media","EndpointAddress":null}
```

Anything else gets nothing. Each answered query is logged in one line, and a reply that fails to send in one more.
Replies leave through the host's ordinary routing table. It listens on IPv4 only, as the server does and as the clients
ask.

Where this comes from (checked 2026-12-14):

- The server: [`src/Jellyfin.Networking/AutoDiscoveryHost.cs`](https://github.com/jellyfin/jellyfin/blob/645b8138e9a5619627a0a14fbdd4e9187b23d749/src/Jellyfin.Networking/AutoDiscoveryHost.cs)
  listens on IPv4 UDP 7359, matches the text anywhere ignoring case, and answers the sender's address and port with
  [`ServerDiscoveryInfo`](https://github.com/jellyfin/jellyfin/blob/645b8138e9a5619627a0a14fbdd4e9187b23d749/MediaBrowser.Model/ApiClient/ServerDiscoveryInfo.cs):
  `Address`, `Id`, `Name` and `EndpointAddress`, which it leaves null.
- The webOS client: [`services/service.js`](https://github.com/jellyfin/jellyfin-webos/blob/407a1307bf6bf19041674ea7ee1fbbc2fb33577c/services/service.js)
  broadcasts from an IPv4 socket bound to port 7359 (its IPv6 code is commented out), and keeps a reply whose `Id`,
  `Name` and `Address` are strings.
- The Android and Android TV clients use [jellyfin-sdk-kotlin](https://github.com/jellyfin/jellyfin-sdk-kotlin/blob/6b9ae9cb717846a697cadc031d56ecb19013a3b7/jellyfin-core/src/jvmCommonMain/kotlin/org/jellyfin/sdk/discovery/LocalServerDiscovery.kt):
  it broadcasts from a random port, listens until 500 ms pass with no reply, requires `Address`, `Id` and `Name`, and
  keeps one server per `Id`. Android TV [connects to `Address`](https://github.com/jellyfin/jellyfin-androidtv/blob/0175d135c764c6dbf5c5c143690c63773e012800/app/src/main/java/org/jellyfin/androidtv/util/sdk/ModelExtensions.kt)
  and parses `Id` as a UUID.
- Navidrome answers the same query with the same JSON:
  [`server/jellyfin/discovery.go`](https://github.com/navidrome/navidrome/blob/04b3139146eced97763aa8cda362f641c9ea7278/server/jellyfin/discovery.go).

## The config

```
# a comment
network 192.0.2.0/24
network 198.51.100.0/24

server 0123456789abcdef0123456789abcdef "Media" https://media.example.com
```

- `network ADDRESS/PREFIX`: senders to answer, an IPv4 network with no host bits set; repeatable, at least one.
  Senders outside every network get no answer, so the replies stay on the networks named here (`0.0.0.0/0` answers
  everyone, which makes it a reflector for forged senders if the port is reachable from outside). They also need the
  firewall to let UDP 7359 in from them.
- `server ID NAME ADDRESS`: a server to answer with; repeatable, at least one, each with its own id.
  - `ID` is the server's id, a UUID: the server logs it at start (`ServerId: …`), and a client shows the same server
    twice when the ids differ. Written with or without hyphens, and sent as written.
  - `NAME` is the name clients show. A name with spaces goes in double quotes; it can't contain a `"`.
  - `ADDRESS` is the URL clients connect to, starting `http://` or `https://`.

A `#` outside quotes starts a comment, so an address with a `#` goes in double quotes. The replies are a copy of what
the server would say: a renamed server, or one at a new address, keeps the old answer until the config is updated.

## Running it

The image, `docker.io/ekxr/jellyfin-discovery-static:latest` (arm64), holds nothing but the program, which runs as
uid and gid 65534 and reads `/config/jellyfin-discovery-static.conf`. It needs the host's network, as the broadcasts
arrive on the host's own interfaces, and no capabilities: port 7359 is above 1024.

```bash
podman run --rm --network host --cap-drop all --read-only --init -v ./config:/config:ro docker.io/ekxr/jellyfin-discovery-static:latest
```

`--init`: as PID 1 the program would ignore SIGTERM, and a stop would wait for a SIGKILL. Run it where something
restarts it, such as a systemd unit (or a Quadlet) with `Restart=always`.

Outside a container: `jellyfin-discovery-static CONFIG`; `--version` prints the version. Linux, as it is built and
tested there. Run it on a host the clients' broadcasts reach (on their network, or the router).

### First-run errors

Each stops the start with one line and exit status 1:

- `reading /config/jellyfin-discovery-static.conf: No such file or directory`: the config isn't there yet, or the volume
  isn't mounted at `/config`.
- `reading /config/jellyfin-discovery-static.conf: Permission denied`: uid 65534 can't read the config; make it
  readable by all (`chmod 644`), or by that uid.
- `…: line N: …`: a mistake in the config, on that line.
- `binding UDP 7359: Address already in use`: something on the host already holds port 7359, often the Jellyfin server
  itself on the host's network. That server answers by itself and needs no responder; otherwise, stop whatever holds
  the port.

## Building

`cargo test` and `cargo build --release`; no dependencies. The image: `podman build -f Containerfile .`, which runs
the checks first. CI (`.github/workflows/image.yml`) builds every pull request and publishes every push to `main` as
`latest` on Docker Hub, and rebuilds and publishes it monthly: the program is linked statically, so fixes in musl and
Rust's standard library reach the image only with a rebuild. GitHub disables a public repo's scheduled workflows after
60 days without activity in the repo, with an email first; re-enable it in the repo's Actions tab.

## Licence

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT licence](LICENSE-MIT), at your
option. A contribution intentionally submitted for inclusion in this work is dual licensed as above, without any
additional terms or conditions, as the Apache-2.0 licence defines it.
