# http-server-rs

A hand-rolled HTTP/1.1 server built directly on raw TCP sockets in Rust — no
HTTP framework, no HTTP-parsing library, just `std::net` and `std::io`.

## Why

Most backend work happens on top of a framework (Express, Flask, FastAPI,
Actix, ...) that parses requests, routes them, and manages concurrency for
you. This project builds that layer from scratch to demonstrate a working
understanding of what actually happens between "a TCP connection opens" and
"a browser renders a page" — request parsing, routing, concurrent connection
handling, and connection reuse.

Rust was chosen deliberately: its ownership model forces explicit reasoning
about which data can be touched by which thread while handling concurrent
clients, which is the core skill this project is meant to demonstrate.

## Constraints

- Only Rust's standard library (`std::net`, `std::io`, `std::thread`, ...) —
  no crates like `hyper`, `actix-web`, or `tokio` for the core functionality.
- Request line, headers, and routing are all parsed by hand.
- Tested with `curl`, a plain browser, and raw sockets (`nc`) for edge cases
  that clients like `curl` normalize away (e.g. path traversal attempts).

## Features

- **Routing** — request line parsing (method, path, HTTP version) and
  dispatch via a `match` on `(method, path)`.
- **Robust parsing** — headers are read line by line up to the blank line
  that terminates them, with limits on header count/size and graceful
  `400`/`431` responses for malformed or oversized input instead of a crash.
- **Concurrency** — a custom thread pool ([src/threadpool.rs](src/threadpool.rs))
  built on `mpsc` channels and a shared `Arc<Mutex<Receiver>>`, so one slow
  client can't block others. Workers shut down cleanly via `Drop`.
- **Static file serving** — files under [public/](public/) are served with a
  content type derived from the file extension, with protection against path
  traversal (`..` segments are rejected).
- **Keep-alive** — HTTP/1.1 connections are reused across multiple requests
  by default, with request bodies framed via `Content-Length` and an
  idle-connection timeout so a stalled client can't hold a worker forever.

## Running

```sh
cargo run --release
```

The server listens on `http://127.0.0.1:7878`.

## Load testing

A small concurrent load tester is included as an example (pure `std`, no
external benchmarking tool required):

```sh
cargo run --release --example loadtest -- [threads] [requests_per_thread] [path]
```

Defaults to 20 threads x 100 requests. Reports throughput and p50/p90/p99
latency. Note these numbers are a localhost sanity check (confirms no
concurrency bugs or dropped requests under load), not a production
performance benchmark.

## Not implemented (out of scope)

TLS/HTTPS, chunked transfer encoding, HTTP/2, and request bodies for methods
other than GET.
