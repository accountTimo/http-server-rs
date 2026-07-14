//! Minimal concurrent load tester for http-server-rs.
//!
//! Usage:
//!   cargo run --release --example loadtest -- [threads] [requests_per_thread] [path]
//!
//! Defaults: 20 threads, 100 requests each (2000 total), path "/".
//! The target server is assumed to be running on 127.0.0.1:7878.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

struct RequestResult {
    latency: Duration,
    status: Option<u16>,
}

fn send_request(path: &str) -> RequestResult {
    let start = Instant::now();

    let status = (|| -> std::io::Result<u16> {
        let mut stream = TcpStream::connect("127.0.0.1:7878")?;
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(request.as_bytes())?;

        let mut response = Vec::new();
        stream.read_to_end(&mut response)?;

        let text = String::from_utf8_lossy(&response);
        let status_line = text.lines().next().unwrap_or("");
        let code = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<u16>().ok())
            .ok_or_else(|| std::io::Error::other("no status code"))?;
        Ok(code)
    })()
    .ok();

    RequestResult {
        latency: start.elapsed(),
        status,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let threads: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(20);
    let per_thread: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(100);
    let path = args.get(3).cloned().unwrap_or_else(|| "/".to_string());
    let total = threads * per_thread;

    println!(
        "Load testing http://127.0.0.1:7878{path} with {threads} threads x {per_thread} requests ({total} total)"
    );

    let (tx, rx) = mpsc::channel();
    let start = Instant::now();

    let mut handles = Vec::with_capacity(threads);
    for _ in 0..threads {
        let tx = tx.clone();
        let path = path.clone();
        handles.push(thread::spawn(move || {
            for _ in 0..per_thread {
                tx.send(send_request(&path)).unwrap();
            }
        }));
    }
    drop(tx);

    let mut results = Vec::with_capacity(total);
    for result in rx {
        results.push(result);
    }
    for handle in handles {
        handle.join().unwrap();
    }

    let elapsed = start.elapsed();

    let ok_count = results.iter().filter(|r| r.status == Some(200)).count();
    let err_count = results.len() - ok_count;

    let mut latencies: Vec<Duration> = results.iter().map(|r| r.latency).collect();
    latencies.sort();

    let percentile = |p: f64| -> Duration {
        if latencies.is_empty() {
            return Duration::ZERO;
        }
        let idx = ((latencies.len() as f64 - 1.0) * p) as usize;
        latencies[idx]
    };

    let total_secs = elapsed.as_secs_f64();
    let rps = results.len() as f64 / total_secs;

    println!("\n--- results ---");
    println!("total requests : {}", results.len());
    println!("successful (200): {ok_count}");
    println!("failed          : {err_count}");
    println!("elapsed         : {:.3}s", total_secs);
    println!("throughput      : {:.1} req/s", rps);
    println!("latency p50     : {:?}", percentile(0.50));
    println!("latency p90     : {:?}", percentile(0.90));
    println!("latency p99     : {:?}", percentile(0.99));
    println!("latency max     : {:?}", latencies.last().copied().unwrap_or_default());
}
