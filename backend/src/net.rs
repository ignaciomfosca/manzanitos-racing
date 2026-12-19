//! Talking to the PS5 over the local network (UDP).
//!
//! We send a small "heartbeat" to the PS5 (port 33739) every second. GT7
//! answers with about 60 encrypted packets a second on port 33740. If the
//! heartbeat stops, GT7 stops sending after a few seconds.

use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use crate::gt7::{self, PacketType};

pub const HEARTBEAT_EVERY: Duration = Duration::from_secs(1);

/// Opens the UDP port that GT7 sends to.
pub fn open_socket() -> io::Result<UdpSocket> {
    let sock = UdpSocket::bind(("0.0.0.0", gt7::RECEIVE_PORT)).map_err(|e| {
        io::Error::new(
            e.kind(),
            format!(
                "Port {} is busy. Is another copy of Manzanitos Racing running?",
                gt7::RECEIVE_PORT
            ),
        )
    })?;
    sock.set_broadcast(true)?;
    sock.set_read_timeout(Some(Duration::from_millis(500)))?;
    Ok(sock)
}

/// This computer's address on the home network.
pub fn my_local_ip() -> io::Result<Ipv4Addr> {
    let probe = UdpSocket::bind("0.0.0.0:0")?;
    probe.connect("8.8.8.8:80")?; // sends nothing, just picks the network card
    match probe.local_addr()?.ip() {
        IpAddr::V4(ip) => Ok(ip),
        IpAddr::V6(_) => Err(io::Error::other("no IPv4 address")),
    }
}

/// Receives one packet. None on timeout or any network hiccup.
///
/// Windows reports a "connection reset" on UDP when a heartbeat bounces,
/// so every error just means "nothing this time" and we keep going.
pub fn receive(sock: &UdpSocket, buf: &mut [u8]) -> Option<(usize, IpAddr)> {
    sock.recv_from(buf).ok().map(|(n, from)| (n, from.ip()))
}

/// Asks GT7 for telemetry. Call it every HEARTBEAT_EVERY.
pub fn heartbeat(sock: &UdpSocket, ps5: IpAddr, ptype: PacketType) {
    let _ = sock.send_to(
        ptype.letter().as_bytes(),
        SocketAddr::new(ps5, gt7::SEND_PORT),
    );
}

/// Shouts hello to the whole home network and waits for GT7 to answer.
pub fn find_ps5(sock: &UdpSocket, ptype: PacketType, seconds: f64) -> Option<IpAddr> {
    let me = my_local_ip().ok()?;
    let [a, b, c, _] = me.octets();
    println!("Looking for the PS5 on {a}.{b}.{c}.0/24 ...");
    let hello = ptype.letter().as_bytes();
    let mut targets = vec![Ipv4Addr::new(a, b, c, 255), Ipv4Addr::BROADCAST];
    let total = Duration::from_secs_f64(seconds);
    let start = Instant::now();
    let mut swept = false;
    let mut buf = [0u8; 4096];
    while start.elapsed() < total {
        for ip in &targets {
            let _ = sock.send_to(hello, (*ip, gt7::SEND_PORT));
        }
        // Some routers block broadcasts, so halfway through also knock on every door.
        if !swept && start.elapsed() > total / 2 {
            targets.extend((1..=254).map(|d| Ipv4Addr::new(a, b, c, d)));
            swept = true;
        }
        if let Some((n, ip)) = receive(sock, &mut buf) {
            if gt7::decrypt(&buf[..n]).is_some() {
                return Some(ip);
            }
        }
    }
    None
}
